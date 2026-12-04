// NOAA fractional-year approximation, https://gml.noaa.gov/grad/solcalc/solareqns.PDF
// All clock labels use the station's civil time.
function solarDay(weather,now=Date.now()){
  if(!weather)return null;
  const {lat,lon}=weather,astro=weather.astronomy||[];
  let offset=weather.utcMinutes;
  if(!Number.isFinite(offset))return null;
  const local=new Date(now+offset*60000),midnight=Date.UTC(local.getUTCFullYear(),local.getUTCMonth(),local.getUTCDate());
  const day=86400000,rad=Math.PI/180;
  function events(base){
    const date=new Date(base),year=date.getUTCFullYear(),key=date.toISOString().slice(0,10);
    const record=astro.find(d=>d.date===key);
    function minute(value){
      const m=/(?:^|T)(\d{1,2}):(\d{2})(?:\s*([AP]M))?$/i.exec(value||'');
      return m?(m[3]?Number(m[1])%12+(/P/i.test(m[3])?12:0):Number(m[1]))*60+Number(m[2]):null;
    }
    const rise=minute(record?.rise),set=minute(record?.set);
    if(rise!==null&&set!==null&&set>rise)return {rise,set};
    if(!Number.isFinite(lat)||!Number.isFinite(lon)||Math.abs(lat)>90||Math.abs(lon)>180)return null;
    const g=2*Math.PI*(base-Date.UTC(year,0,1))/(Date.UTC(year+1,0,1)-Date.UTC(year,0,1));
    const eq=229.18*(.000075+.001868*Math.cos(g)-.032077*Math.sin(g)-.014615*Math.cos(2*g)-.040849*Math.sin(2*g));
    const dec=.006918-.399912*Math.cos(g)+.070257*Math.sin(g)-.006758*Math.cos(2*g)+.000907*Math.sin(2*g)-.002697*Math.cos(3*g)+.00148*Math.sin(3*g);
    const angle=(Math.cos(90.833*rad)-Math.sin(lat*rad)*Math.sin(dec))/(Math.cos(lat*rad)*Math.cos(dec));
    if(Math.abs(angle)>1)return {polar:angle<0?'极昼':'极夜'};
    const span=4*Math.acos(angle)/rad,noon=720-4*lon-eq+offset;
    return {rise:Math.round(noon-span),set:Math.round(noon+span)};
  }
  const today=events(midnight);if(!today)return null;
  if(today.polar)return {sunrise:'—',sunset:'—',progress:today.polar==='极昼'?1:0,label:today.polar};
  const mins=local.getUTCHours()*60+local.getUTCMinutes(),{rise,set}=today;
  const fmt=n=>{const m=(n%1440+1440)%1440;return String(Math.floor(m/60)).padStart(2,'0')+':'+String(m%60).padStart(2,'0');};
  const lit=mins>=rise&&mins<set,wait=mins<rise?rise-mins:lit?set-mins:1440+(events(midnight+day)?.rise??rise)-mins;
  return {sunrise:fmt(rise),sunset:fmt(set),progress:Math.max(0,Math.min(1,(mins-rise)/(set-rise))),label:'距日'+(lit?'落 ':'出 ')+(wait<60?wait+' 分钟':Math.floor(wait/60)+' 小时 '+wait%60+' 分钟')};
}
if(typeof module!=='undefined')module.exports={solarDay};
