const WWO = { 113: 0, 116: 2, 119: 3, 122: 3, 143: 45, 248: 45, 260: 48, 176: 80, 263: 51, 266: 53, 281: 56, 284: 57, 293: 61, 296: 61, 299: 63, 302: 63, 305: 65, 308: 65,
  311: 66, 314: 67, 353: 80, 356: 81, 359: 82, 179: 71, 182: 66, 185: 66, 227: 73, 230: 75, 317: 66, 320: 71, 323: 71, 326: 71, 329: 73, 332: 73, 335: 75, 338: 75,
  350: 77, 362: 85, 365: 85, 368: 85, 371: 86, 374: 77, 377: 77, 200: 95, 386: 95, 389: 95, 392: 96, 395: 96 };
async function weatherWttr(q,getJSON) {
  const city=q.raw;
  // wttr 对「北京朝阳」会直接返回辽宁朝阳。限定省份时把已核实的站点坐标交给 wttr。
  let place=city;
  if(q.province){
    let station;
    try{station=(await stations(getJSON,q,true)).find(p=>p.lat!=null&&p.lon!=null);}catch{}
    const p=station?{latitude:station.lat,longitude:station.lon}:await location(getJSON,q);
    if(!p)return {notFound:true};
    place=p.latitude+','+p.longitude;
  }
  const f = await getJSON('https://wttr.in/' + encodeURIComponent(place) + '?format=j1&lang=zh');
  const c = f.current_condition && f.current_condition[0];
  if (!c) return { notFound: true };
  const code = n => WWO[+n] ?? 3;
  return {
    source:'wttr', city,lat:number(f.nearest_area?.[0]?.latitude),lon:number(f.nearest_area?.[0]?.longitude),
    utcMinutes:wttrOffset(c,f.nearest_area?.[0]),astronomy:(f.weather||[]).map(d=>({date:d.date,rise:d.astronomy?.[0]?.sunrise,set:d.astronomy?.[0]?.sunset})), temp: +c.temp_C, code: code(c.weatherCode), hum: +c.humidity, wind: +c.windspeedKmph,
    days: (f.weather || []).map(d => ({ d: d.date, code: code((d.hourly && d.hourly[4] || d.hourly?.[0] || {}).weatherCode), max: +d.maxtempC, min: +d.mintempC })),
  };
}

function wttrOffset(c,area){
  const known=number(area?.timezone?.[0]?.utcOffset);
  if(known!==null)return known*60;
  if(area?.country?.[0]?.value==='China')return 480;
  const clock=text=>{const m=/(\d{1,2}):(\d\d)\s*([AP]M)$/i.exec(text||'');return m?(Number(m[1])%12+(/P/i.test(m[3])?12:0))*60+Number(m[2]):null;};
  const local=clock(c.localObsDateTime),utc=clock(c.observation_time);
  if(local===null||utc===null)return null;
  let diff=local-utc;
  const lon=number(area?.longitude);
  if(lon!==null)diff+=1440*Math.round((lon*4-diff)/1440);
  return diff>=-720&&diff<=840?diff:null;
}
const provinces='黑龙江 吉林 辽宁 河北 河南 山东 山西 陕西 甘肃 青海 江苏 浙江 安徽 福建 江西 湖北 湖南 广东 海南 四川 贵州 云南 北京 天津 上海 重庆 内蒙古 广西 西藏 宁夏 新疆 香港 澳门 台湾'.split(' ');
const normalize=s=>String(s??'').trim().toLowerCase().replace(/(特别行政区|壮族自治区|回族自治区|维吾尔自治区|自治区|省|市|地区|区|县)$/,'');
const aliases={昆山:'Kunshan',朝阳:'Chaoyang',东京:'Tokyo',首尔:'Seoul',伦敦:'London',纽约:'New York',新加坡:'Singapore'};
const domestic=new Set(['CN','HK','MO','TW']);
function cityQuery(city){
  const raw=city.trim(),compact=raw.replace(/\s+/g,'');
  const province=provinces.find(p=>compact.startsWith(p)&&normalize(compact)!==p);
  const tail=province?compact.slice(province.length).replace(/^(特别行政区|壮族自治区|回族自治区|维吾尔自治区|自治区|省|市)/,''):raw;
  return {raw,province,core:normalize(tail)||raw};
}
const cmaNames='晴 多云 阴 阵雨 雷阵雨 雷阵雨伴有冰雹 雨夹雪 小雨 中雨 大雨 暴雨 大暴雨 特大暴雨 阵雪 小雪 中雪 大雪 暴雪 雾 冻雨 沙尘暴 小到中雨 中到大雨 大到暴雨 暴雨到大暴雨 大暴雨到特大暴雨 小到中雪 中到大雪 大到暴雪 浮尘 扬沙 强沙尘暴'.split(' ');
const cmaCodes=[0,2,3,80,95,96,68,61,63,65,82,82,82,85,71,73,75,75,45,66,100,63,65,82,82,82,73,75,75,100,100,100];
const otherCodes={32:['浓雾',45],49:['强浓雾',45],53:['霾',101],54:['中度霾',101],55:['重度霾',101],56:['严重霾',101],57:['大雾',45],58:['特强浓雾',45],97:['雨',61],98:['雪',71],99:['无观测',null],301:['雨',61],302:['雪',71]};
function number(x){const n=parseFloat(x);return Number.isFinite(n)&&n!==9999?n:null;}
function conditions(id,word){
  const label=typeof word==='string'&&!['','-','9999'].includes(word.trim())?word.trim():'';
  const k=number(id)??cmaNames.indexOf(label);
  const text=label||cmaNames[k]||otherCodes[k]?.[0];
  const code=cmaCodes[k]??otherCodes[k]?.[1]??Object.values(otherCodes).find(a=>a[0]===label)?.[1];
  return text&&k!==99?{text,code:code??null}:null;
}
async function stations(get,q,nmc){
  const root=nmc?'https://www.nmc.cn/essearch/api/autocomplete':'https://weather.cma.cn/api/autocomplete';
  const matches=[];
  for(const term of new Set([q.raw,q.core])){
    const r=await get(root+'?q='+encodeURIComponent(term)+'&limit=10');
    if(!Array.isArray(r.data))throw Error('站点查询失败');
    for(const line of r.data){
      const [id,name,area,country,lon,lat]=String(line).split('|');
      if(!id||!name||!(/^[A-Za-z0-9]+$/.test(id)))continue;
      if(!nmc && country!=='中国')continue;
      if(nmc&&q.province&&!area?.includes(q.province))continue;
      if(normalize(name)!==q.core && !(normalize(area)===q.core&&!nmc))continue;
      if(!matches.some(p=>p.id===id))matches.push({id,name,area,lon:number(lon),lat:number(lat)});
    }
    if(matches.length)break;
  }
  return matches;
}
function stationWeather(data,station,nmc){
  if(!data||typeof data!=='object')return null;
  const real=nmc?data.real?.weather:data.now,wind=nmc?data.real?.wind?.speed:real?.windSpeed;
  if(number(real?.temperature)==null)return null;
  const forecast=nmc?data.predict?.detail:data.daily;
  if(!forecast?.length)return null;
  const daily=forecast.map(day=>nmc?{date:day.date,high:day.day?.weather?.temperature,low:day.night?.weather?.temperature,dayCode:day.day?.weather?.img,dayText:day.day?.weather?.info,nightCode:day.night?.weather?.img,nightText:day.night?.weather?.info}:day);
  const local=new Date(Date.now()+8*3600000),night=local.getUTCHours()<6||local.getUTCHours()>=18;
  const today=daily.find(d=>String(d.date).replaceAll('/','-')===local.toISOString().slice(0,10))||daily[0];
  const forecastNow=night?conditions(today.nightCode,today.nightText):conditions(today.dayCode,today.dayText);
  const now=conditions(real.weatherCode??real.img,real.weatherText??real.info)||forecastNow||{text:'暂无现象',code:null};
  return {city:station.name,source:'cma',lat:number(data.location?.latitude??data.location?.lat??data.station?.latitude??station.lat),lon:number(data.location?.longitude??data.location?.lon??data.station?.longitude??station.lon),utcMinutes:480,astronomy:daily.map(d=>({date:d.date,rise:d.sunrise,set:d.sunset})),...now,temp:number(real.temperature),hum:number(real.humidity),wind:number(wind)==null?null:number(wind)*3.6,
    days:daily.map(d=>({d:String(d.date).replaceAll('/','-'),...conditions(d.dayCode,d.dayText),max:number(d.high),min:number(d.low)}))};
}
async function cma(get,q){
  let failed=false;
  for(const nmc of [false,true]){
    try{
      for(const st of await stations(get,q,nmc)){
        const url=nmc?'https://www.nmc.cn/rest/weather?stationid=':'https://weather.cma.cn/api/weather/view?stationid=';
        const data=(await get(url+st.id)).data;
        if(!nmc&&q.province&&!String(data?.location?.path).includes(q.province))continue;
        const wx=stationWeather(data,st,nmc);
        if(wx)return wx;failed=true;
      }
    }catch{failed=true;}
  }
  return {notFound:!failed};
}
async function location(get,q){
  const weight={PPLC:6,PPLA:5,PPLA2:4,PPLA3:3,PPLA4:2,PPL:1};
  let best=null,bestScore=-Infinity;
  for(const term of new Set([q.core,aliases[q.core]].filter(Boolean))){
    let r;
    try{r=await get('https://geocoding-api.open-meteo.com/v1/search?count=15&language=zh&name='+encodeURIComponent(term));}
    catch(e){if(best)continue;throw e;}
    for(const p of r.results||[]){
      if(q.province&&!String(p.admin1||'').includes(q.province))continue;
      const exact=[q.core,normalize(term)].includes(normalize(p.name));
      const score=(exact?45:0)+(weight[p.feature_code]||0)*12+Math.log10(1+(p.population||0))*2;
      if(score>bestScore){best=p;bestScore=score;}
    }
  }
  // 部分城市辖区没有独立的 GeoNames 记录，用已核对省份的国家站坐标查询同一全球预报。
  if(q.province && (!best||!weight[best.feature_code]||normalize(best.name)!==q.core)){
    try{
      const st=(await stations(get,q,true)).find(p=>p.lat!=null&&p.lon!=null);
      if(st)return {name:st.name,latitude:st.lat,longitude:st.lon,country_code:'CN'};
    }catch(e){if(!best)throw e;}
  }
  return best;
}
async function openMeteo(get,q,p){
  if(!p)return {notFound:true};
  const r=await get('https://api.open-meteo.com/v1/forecast?latitude='+p.latitude+'&longitude='+p.longitude+'&timezone=auto&forecast_days=6&wind_speed_unit=kmh&current=temperature_2m,relative_humidity_2m,weather_code,wind_speed_10m&daily=weather_code,temperature_2m_max,temperature_2m_min,sunrise,sunset');
  const c=r.current,d=r.daily;if(number(c?.temperature_2m)==null||!d?.time)throw Error('预报缺少实况');
  return {source:'openmeteo',lat:p.latitude,lon:p.longitude,utcMinutes:Number.isFinite(r.utc_offset_seconds)?r.utc_offset_seconds/60:null,astronomy:d.time.map((date,i)=>({date,rise:d.sunrise?.[i],set:d.sunset?.[i]})),city:aliases[q.core]&&normalize(p.name)===normalize(aliases[q.core])?q.core:p.name,temp:c.temperature_2m,code:c.weather_code,hum:c.relative_humidity_2m,wind:c.wind_speed_10m,
    days:d.time.map((date,i)=>({d:date,code:d.weather_code[i],max:d.temperature_2m_max[i],min:d.temperature_2m_min[i]}))};
}
async function fetchCity(source,city,get){
  const q=cityQuery(city);
  if(source==='wttr')return weatherWttr(q,get);
  if(source==='openmeteo')return openMeteo(get,q,await location(get,q));
  const result=await cma(get,q);
  if(result.temp!=null)return result;
  if(!q.province){
    const p=await location(get,q);
    if(p&&!domestic.has(p.country_code))return openMeteo(get,q,p);
  }
  if(!result.notFound)throw Error('气象站数据暂不可用');
  return result;
}
const {solarDay}=require('./ui/solar');
module.exports={solarDay,async fetchCity(source,city,get){
  const w=await fetchCity(source,city,get),sun=solarDay(w);
  return sun?{...w,...sun}:w;
}};
