import assert from 'node:assert/strict';
import {createRequire} from 'node:module';
const {fetchCity}=createRequire(import.meta.url)('../assets/weather.js');
const start=Math.floor(Date.now()/3600000)*3600000;
const dates=Array.from({length:7},(_,i)=>new Date(start+i*86400000).toISOString().slice(0,10));
const times=Array.from({length:18},(_,i)=>new Date(start+i*3600000).toISOString().slice(0,16));
let calls=0;
const w=await fetchCity('openmeteo','London',async link=>{
  const url=new URL(link);
  if(url.hostname==='geocoding-api.open-meteo.com')return {results:[{name:'London',latitude:51,longitude:0}]};
  calls++;
  assert.equal(url.searchParams.get('forecast_days'),'7');
  assert.ok(url.searchParams.get('hourly').includes('precipitation_probability'));
  return {utc_offset_seconds:0,current:{temperature_2m:18,weather_code:0,apparent_temperature:17,wind_direction_10m:0},
    hourly:{time:times,temperature_2m:times.map(()=>15),weather_code:times.map(()=>0),precipitation_probability:times.map(()=>0)},
    daily:{time:dates,temperature_2m_max:dates.map(()=>20),temperature_2m_min:dates.map(()=>9),weather_code:dates.map(()=>1),precipitation_sum:dates.map(()=>1.5),uv_index_max:[2]}};
});
assert.equal(calls,1);assert.equal(w.days.length,7);assert.equal(w.hourly.length,12);
assert.equal(w.hourly[0].precipProb,0);assert.equal(w.windDir,0);
assert.equal(w.days[0].precipMm,1.5);assert.equal(w.feelsLike,17);
for(const nmc of [false,true]){
  const days=dates.map((_,i)=>new Date(start+28800000+i*86400000).toISOString().slice(0,10));
  const result=await fetchCity('cma','北京',async url=>{
    if(nmc&&url.includes('weather.cma.cn'))throw Error('CMA offline');
    if(url.includes('autocomplete'))return {data:['54511|北京|北京|中国|116|39']};
    const daily=days.map(date=>({date,high:28,low:18,dayCode:0,day:{weather:{temperature:28,img:0}},night:{weather:{temperature:18}},sunrise:'06:20',sunset:'17:30'}));
    const now={temperature:21,humidity:52};
    return {data:nmc?{real:{weather:now},predict:{detail:daily}}:{now,daily}};
  });
  assert.equal(result.days.length,7);assert.equal(result.days[6].max,28);
  assert.equal(result.sunrise,'06:20');assert.equal(result.sunset,'17:30');
}
// 23:30 in China. Only the already matched station may supply coordinates.
const realNow=Date.now;
Date.now=()=>Date.parse('2026-12-31T15:30Z');
try{
  const slots=Array.from({length:12},(_,i)=>'2027-01-01T'+String(i).padStart(2,'0')+':00');
  const previous='2026-12-31T23:00';
  const time=[previous,...slots,slots[0],'2027-01-01T14:00'];
  const extra={utc_offset_seconds:28800,hourly:{time,temperature_2m:time.map(()=>-1),
    weather_code:time.map(()=>3),precipitation_probability:time.map(()=>0),precipitation:time.map(()=>0.2)}};
  async function run({nmc=false,hourly=[],supplement=extra,coordinates=true}={}){
    const requests=[];
    const response=await fetchCity('cma','上海',async url=>{
      if(nmc&&url.includes('weather.cma.cn'))throw Error('unavailable');
      if(url.includes('autocomplete'))return {data:['58367|上海|上海市|中国'+(coordinates?'|121.43|31.19':'')]};
      if(url.startsWith('https://api.open-meteo.com/')){
        requests.push(new URL(url));
        if(supplement==='timeout')throw Error('timeout');
        return supplement;
      }
      const today={date:'2026/12/31',dayCode:0,high:10,low:2,day:{weather:{temperature:10,img:0}},night:{weather:{temperature:2}}};
      const now={temperature:5,humidity:80};
      return {data:nmc?{real:{weather:now},predict:{detail:[today]},hourly:{data:hourly}}:{now,daily:[today],hourly}};
    });
    assert.equal(response.source,'cma');assert.equal(response.temp,5);assert.equal(response.hum,80);
    assert.equal(response.days[0].max,10);assert.equal(response.city,'上海');
    return {response,requests};
  }
  for(const nmc of [false,true]){
    const {response,requests}=await run({nmc});
    assert.deepEqual(response.hourly.map(h=>h.time),slots);
    assert.equal(response.hourly[0].precipProb,0);assert.equal(response.hourly[0].precipMm,0.2);
    assert.equal(response.hourly[0].source,'openmeteo');
    assert.equal(requests.length,1);
    const q=requests[0].searchParams;
    assert.equal(q.get('latitude'),'31.19');assert.equal(q.get('longitude'),'121.43');
    assert.equal(q.get('forecast_hours'),'13');assert.equal(q.get('timezone'),'Asia/Shanghai');
    assert.equal(q.has('current')||q.has('daily'),false);
  }
  const full=slots.slice(0,6).map(time=>({time,temperature:0,weatherCode:0}));
  const hourly=[{time:previous,temperature:15},full[1],{time:slots[3],temperature:9999},...full.slice(2),{time:slots[6],temperature:4}];
  const partial=await run({hourly});
  assert.equal(partial.requests.length,1);
  assert.equal(partial.response.hourly[0].temp,-1);
  assert.equal(partial.response.hourly[1].temp,0);
  assert.equal(partial.response.hourly[1].code,0);
  assert.deepEqual(partial.response.hourly.map(h=>h.time),slots);
  assert.equal((await run({hourly:full})).requests.length,0);
  assert.equal((await run({coordinates:false})).requests.length,0);
  for(const supplement of ['timeout',null,{...extra,utc_offset_seconds:0},{utc_offset_seconds:28800,hourly:{time:'invalid'}}]){
    const {response}=await run({hourly:[full[1]],supplement});
    assert.deepEqual(response.hourly.map(h=>h.time),[slots[1]]);
  }
}finally{Date.now=realNow}
console.log('Open-Meteo, CMA, NMC and mixed hourly weather fixtures passed');
