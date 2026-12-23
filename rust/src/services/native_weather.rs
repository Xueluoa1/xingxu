//! Worker-side weather providers for native-only sessions. Keep the same
//! HTTPS allowlist and response schema as assets/weather.js and bridge.js.
use crate::config::{list,now,string};
use serde_json::{json,Value as V};
use std::time::Instant;

type Get<'a>=dyn Fn(&str)->Option<V>+'a;
fn num(v:&V)->Option<f64>{
    v.as_f64().or_else(||string(v).trim().parse().ok()).filter(|n|n.is_finite() && *n!=9999.)
}
fn pick<'a>(v:&'a V,keys:&[&str])->&'a V{
    keys.iter().map(|k|&v[*k]).find(|x|!x.is_null()).unwrap_or(&V::Null)
}
fn esc(s:&str)->String{
    url::form_urlencoded::byte_serialize(s.as_bytes()).collect::<String>().replace('+',"%20")
}
const SUFFIX:[&str;10]=["特别行政区","壮族自治区","回族自治区","维吾尔自治区","自治区","省","市","地区","区","县"];
fn norm(s:&str)->String{
    let s=s.trim();
    SUFFIX.iter().find_map(|x|s.strip_suffix(*x)).unwrap_or(s).to_lowercase()
}
struct Query<'a>{raw:&'a str,core:String,province:&'static str,alias:&'static str}
fn query(city:&str)->Query<'_>{
    let raw=city.trim();
    let compact=raw.split_whitespace().collect::<String>();
    let province="黑龙江 吉林 辽宁 河北 河南 山东 山西 陕西 甘肃 青海 江苏 浙江 安徽 福建 江西 湖北 湖南 广东 海南 四川 贵州 云南 北京 天津 上海 重庆 内蒙古 广西 西藏 宁夏 新疆 香港 澳门 台湾".split_whitespace()
        .find(|p|compact.starts_with(p)&&norm(&compact)!=*p).unwrap_or("");
    let tail=&compact[province.len()..];
    let mut core=norm(if province.is_empty(){raw}else{SUFFIX[..7].iter().find_map(|s|tail.strip_prefix(*s)).unwrap_or(tail)});
    if core.is_empty(){core=raw.into()}
    let alias=match core.as_str(){"昆山"=>"Kunshan","朝阳"=>"Chaoyang","东京"=>"Tokyo","首尔"=>"Seoul","伦敦"=>"London","纽约"=>"New York","新加坡"=>"Singapore",_=>""};
    Query{raw,core,province,alias}
}
fn stations(get:&Get,q:&Query,nmc:bool)->Option<Vec<V>>{
    let root=if nmc{"https://www.nmc.cn/essearch/api/autocomplete"}else{"https://weather.cma.cn/api/autocomplete"};
    let mut found=vec![];
    for term in [q.raw,q.core.as_str()]{
        let r=get(&format!("{root}?q={}&limit=10",esc(term)))?;
        for line in r["data"].as_array()?.iter().take(10){
            let mut f=string(line).split('|');
            let [id,name,area,country,lon,lat]=std::array::from_fn(|_|f.next().unwrap_or(""));
            if id.is_empty()||id.len()>64||!id.bytes().all(|b|b.is_ascii_alphanumeric())||name.is_empty()
                || (!nmc && country!="中国") || (nmc && !area.contains(q.province))
                || (norm(name)!=q.core && (nmc||norm(area)!=q.core))
                || found.iter().any(|s:&V|s["id"]==id){continue}
            found.push(json!({"id":id,"name":name,"latitude":num(&json!(lat)),"longitude":num(&json!(lon)),"country_code":"CN"}));
        }
        if !found.is_empty()||q.raw==q.core{break}
    }
    Some(found)
}
fn station_coord(get:&Get,q:&Query)->Option<V>{
    stations(get,q,true)?.into_iter().find(|v|v["latitude"].is_number()&&v["longitude"].is_number())
}
fn location(get:&Get,q:&Query)->Option<V>{
    let weight=|p:&V|match string(&p["feature_code"]){"PPLC"=>6,"PPLA"=>5,"PPLA2"=>4,"PPLA3"=>3,"PPLA4"=>2,"PPL"=>1,_=>0};
    let mut best=V::Null;
    let mut high=f64::NEG_INFINITY;
    for term in [q.core.as_str(),q.alias].into_iter().filter(|s|!s.is_empty()){
        let Some(r)=get(&format!("https://geocoding-api.open-meteo.com/v1/search?count=15&language=zh&name={}",esc(term)))else{
            if best.is_null(){return None}continue
        };
        for p in list(&r["results"]).iter().take(15){
            if !string(&p["admin1"]).contains(q.province){continue}
            let n=norm(string(&p["name"]));
            let score=if n==q.core||n==norm(term){45.}else{0.}
                +weight(p) as f64*12.+(1.+num(&p["population"]).unwrap_or(0.)).log10()*2.;
            if score>high{best=p.clone();high=score}
        }
    }
    if !q.province.is_empty()&&(weight(&best)==0||norm(string(&best["name"]))!=q.core){
        if let Some(st)=station_coord(get,q){return Some(st)}
    }
    Some(best)
}

fn conditions(id:&V,word:&V)->V{
    const NAMES:&str="晴 多云 阴 阵雨 雷阵雨 雷阵雨伴有冰雹 雨夹雪 小雨 中雨 大雨 暴雨 大暴雨 特大暴雨 阵雪 小雪 中雪 大雪 暴雪 雾 冻雨 沙尘暴 小到中雨 中到大雨 大到暴雨 暴雨到大暴雨 大暴雨到特大暴雨 小到中雪 中到大雪 大到暴雪 浮尘 扬沙 强沙尘暴";
    const CODES:[i32;32]=[0,2,3,80,95,96,68,61,63,65,82,82,82,85,71,73,75,75,45,66,100,63,65,82,82,82,73,75,75,100,100,100];
    let label=match string(word).trim(){"-"|"9999"=>"",v=>v};
    let k=num(id).map(|n|n as usize).or_else(||NAMES.split_whitespace().position(|s|s==label)).unwrap_or(usize::MAX);
    if k==99{return V::Null}
    let other=[(32,"浓雾",45),(49,"强浓雾",45),(53,"霾",101),(54,"中度霾",101),(55,"重度霾",101),(56,"严重霾",101),(57,"大雾",45),(58,"特强浓雾",45),(97,"雨",61),(98,"雪",71),(301,"雨",61),(302,"雪",71)];
    let extra=other.iter().find(|a|a.0==k).or_else(||other.iter().find(|a|a.1==label));
    let text=if label.is_empty(){NAMES.split_whitespace().nth(k.min(32)).or_else(||extra.map(|v|v.1)).unwrap_or("")}else{label};
    if text.is_empty(){V::Null}else{json!({"text":text,"code":CODES.get(k).copied().or_else(||extra.map(|v|v.2))})}
}
fn station_weather(data:&V,station:&V,nmc:bool,at:u64)->Option<V>{
    let r=if nmc{&data["real"]["weather"]}else{&data["now"]};
    let temp=num(&r["temperature"])?;
    let daily=list(if nmc{&data["predict"]["detail"]}else{&data["daily"]});
    let (today,time,_)=calendar(at,480);
    let date=|d:&V|string(&d["date"]).replace('/',"-");
    let d=daily.iter().find(|d|date(d)==today).or_else(||daily.first())?;
    let cond=|d:&V,night:bool|{
        let k=if night{"night"}else{"day"};
        if nmc{let w=&d[k]["weather"];conditions(&w["img"],&w["info"])}
        else{conditions(&d[format!("{k}Code")],&d[format!("{k}Text")])}
    };
    let mut result=conditions(pick(r,&["weatherCode","img"]),pick(r,&["weatherText","info"]));
    if result.is_null(){result=cond(d,!(360..1080).contains(&time))}
    if result.is_null(){result=json!({"text":"暂无现象","code":null})}
    let wind=&data["real"]["wind"];
    let pos=|long:&str,short:&str|[&data["location"][long],&data["location"][short],&data["station"][long],&station[long]].into_iter().find_map(num);
    let hourly=if data["hourly"].is_array(){&data["hourly"]}else{&data["hourly"]["data"]};
    let precip=|v:&V|num(pick(v,&["precipitationProbability","pop"]));
    let rain=|v:&V|num(pick(v,&["precipitation","rainfall"]));
    let hours:Vec<_>=list(hourly).iter().take(240).map(|h|{
        let c=conditions(pick(h,&["weatherCode","img"]),pick(h,&["weatherText","info"]));
        json!({"time":pick(h,&["time","forecastTime","date"]),"temp":num(pick(h,&["temperature","temp"])),"text":c["text"],"code":c["code"],"precipProb":precip(h),"precipMm":rain(h)})
    }).collect();
    let days:Vec<_>=daily.iter().take(16).map(|d|{
        let c=cond(d,false);
        json!({"d":date(d),"text":c["text"],"code":c["code"],"precipProb":precip(d),"precipMm":rain(d),
        "max":num(if nmc{&d["day"]["weather"]["temperature"]}else{&d["high"]}),"min":num(if nmc{&d["night"]["weather"]["temperature"]}else{&d["low"]})})
    }).collect();
    let astro:Vec<_>=daily.iter().take(16).map(|d|json!({"date":date(d),"rise":d["sunrise"],"set":d["sunset"]})).collect();
    Some(json!({"city":station["name"],"source":"cma","temp":temp,"text":result["text"],"code":result["code"],
        "lat":pos("latitude","lat"),"lon":pos("longitude","lon"),"utcMinutes":480,"hum":num(&r["humidity"]),
        "wind":num(if nmc{&wind["speed"]}else{&r["windSpeed"]}).map(|n|n*3.6),
        "feelsLike":num(pick(r,&["feelsLike","feelst","feelstTemperature"])),"pressure":num(pick(r,&["pressure","airpressure"])),
        "windDir":if nmc{&wind["direct"]}else{&r["windDirection"]},"uv":num(&r["uv"]),"days":days,"hourly":hours,"astronomy":astro}))
}
fn meteo_hours(h:&V)->Vec<V>{
    list(&h["time"]).iter().take(180).enumerate().map(|(i,t)|json!({
        "time":t,"temp":num(&h["temperature_2m"][i]),"code":h["weather_code"][i].as_u64(),
        "precipProb":num(&h["precipitation_probability"][i]),"precipMm":num(&h["precipitation"][i])
    })).collect()
}
fn meteo(get:&Get,q:&Query,p:&V)->Option<V>{
    if p.is_null(){return Some(V::Null)}
    let (lat,lon)=(num(&p["latitude"])?,num(&p["longitude"])?);
    let r=get(&format!("https://api.open-meteo.com/v1/forecast?latitude={lat}&longitude={lon}&timezone=auto&forecast_days=7&wind_speed_unit=kmh&current=temperature_2m,relative_humidity_2m,weather_code,wind_speed_10m,wind_direction_10m,apparent_temperature,surface_pressure&hourly=temperature_2m,weather_code,precipitation_probability,precipitation&daily=weather_code,temperature_2m_max,temperature_2m_min,sunrise,sunset,precipitation_probability_max,precipitation_sum,uv_index_max"))?;
    let (c,h,d)=(&r["current"],&r["hourly"],&r["daily"]);
    let temp=num(&c["temperature_2m"])?;
    let dates=d["time"].as_array()?;
    let days:Vec<_>=dates.iter().take(7).enumerate().map(|(i,date)|json!({"d":date,"precipProb":num(&d["precipitation_probability_max"][i]),"precipMm":num(&d["precipitation_sum"][i]),"code":d["weather_code"][i],"max":num(&d["temperature_2m_max"][i]),"min":num(&d["temperature_2m_min"][i])})).collect();
    let hours=meteo_hours(h);
    let astro:Vec<_>=dates.iter().take(7).enumerate().map(|(i,t)|json!({"date":t,"rise":d["sunrise"][i],"set":d["sunset"][i]})).collect();
    let name=string(&p["name"]);
    let city=if !q.alias.is_empty()&&norm(name)==norm(q.alias){&q.core}else{name};
    Some(json!({"city":city,"source":"openmeteo","lat":lat,"lon":lon,"utcMinutes":num(&r["utc_offset_seconds"]).map(|n|n/60.),"astronomy":astro,
        "temp":temp,"code":c["weather_code"],"hum":num(&c["relative_humidity_2m"]),"wind":num(&c["wind_speed_10m"]),"pressure":num(&c["surface_pressure"]),
        "windDir":num(&c["wind_direction_10m"]),"feelsLike":num(&c["apparent_temperature"]),"uv":num(&d["uv_index_max"][0]),"days":days,"hourly":hours}))
}
fn clock(text:&str)->Option<i32>{
    let s=text.trim().to_ascii_uppercase();
    let am=s.ends_with("AM");let pm=s.ends_with("PM");
    let t=if am||pm{s.get(..s.len()-2)?.trim()}else{&s};
    let (hh,mm)=t.rsplit(['T',' ']).next()?.split_once(':')?;
    let h=hh.parse::<i32>().ok()?;
    let m=mm.parse::<i32>().ok()?;
    if !(0..24).contains(&h)||!(0..60).contains(&m){return None}
    Some(60*(if pm{h%12+12}else if am{h%12}else{h})+m)
}
fn wttr(get:&Get,q:&Query)->Option<V>{
    let place=if q.province.is_empty(){q.raw.to_owned()}else{
        let p=station_coord(get,q).or_else(||location(get,q))?;
        if p.is_null(){return Some(V::Null)}
        format!("{},{}",num(&p["latitude"])?,num(&p["longitude"])?)
    };
    let f=get(&format!("https://wttr.in/{}?format=j1&lang=zh",esc(&place)))?;
    let (c,a)=(&f["current_condition"][0],&f["nearest_area"][0]);
    if c.is_null(){return Some(V::Null)}
    let code=|v:&V|match num(&v["weatherCode"]).unwrap_or(0.) as i32{
        113=>0,116=>2,143|248=>45,260=>48,176|353=>80,263=>51,266=>53,281=>56,284=>57,293|296=>61,
        299|302=>63,305|308=>65,311|182|185|317=>66,314=>67,356=>81,359=>82,179|320|323|326=>71,
        227|329|332=>73,230|335|338=>75,350|374|377=>77,362|365|368=>85,371=>86,200|386|389=>95,392|395=>96,_=>3
    };
    let lon=num(&a["longitude"]);
    let offset=num(&a["timezone"][0]["utcOffset"]).map(|n|n*60.).or_else(||{
        if a["country"][0]["value"]=="China"{return Some(480.)}
        let mut diff=(clock(string(&c["localObsDateTime"]))?-clock(string(&c["observation_time"]))?) as f64;
        if let Some(x)=lon{diff+=1440.*((x*4.-diff)/1440.).round()}
        (-720.0..=840.).contains(&diff).then_some(diff)
    });
    let daily=list(&f["weather"]);
    let days:Vec<_>=daily.iter().take(7).map(|d|json!({"d":d["date"],"code":code(d["hourly"].get(4).unwrap_or(&d["hourly"][0])),"max":num(&d["maxtempC"]),"min":num(&d["mintempC"]),"precipMm":null,"precipProb":null})).collect();
    let astro:Vec<_>=daily.iter().take(7).map(|d|json!({"date":d["date"],"rise":d["astronomy"][0]["sunrise"],"set":d["astronomy"][0]["sunset"]})).collect();
    Some(json!({"source":"wttr","city":q.raw,"lat":num(&a["latitude"]),"lon":lon,"utcMinutes":offset,"astronomy":astro,
        "temp":num(&c["temp_C"])?,"code":code(c),"hum":num(&c["humidity"]),"wind":num(&c["windspeedKmph"]),"days":days}))
}
fn provider(get:&Get,source:&str,q:&Query,at:u64)->Option<V>{
    if source=="wttr"{return wttr(get,q)}
    if source=="openmeteo"{return meteo(get,q,&location(get,q)?)}
    let mut failed=false;
    for nmc in [false,true]{
        let Some(matches)=stations(get,q,nmc)else{failed=true;continue};
        let root=if nmc{"https://www.nmc.cn/rest/weather?stationid="}else{"https://weather.cma.cn/api/weather/view?stationid="};
        for st in matches{
            let Some(r)=get(&format!("{root}{}",string(&st["id"])))else{failed=true;break};
            let d=&r["data"];
            if !nmc && !string(&d["location"]["path"]).contains(q.province){continue}
            if let Some(w)=station_weather(d,&st,nmc,at){return Some(w)}
            failed=true;
        }
    }
    if q.province.is_empty(){
        let p=location(get,q)?;
        if !p.is_null()&&!matches!(string(&p["country_code"]),"CN"|"HK"|"MO"|"TW"){return meteo(get,q,&p)}
    }
    (!failed).then_some(V::Null)
}

fn calendar(at:u64,offset:i32)->(String,i32,i64){
    let minutes=(at/60000) as i64+offset as i64;
    let days=minutes.div_euclid(1440);
    let mut n=days;
    let mut year=1970;
    while n>=year_len(year){n-=year_len(year);year+=1}
    while n<0{year-=1;n+=year_len(year)}
    let mut month=1;
    for length in [31,year_len(year)-337,31,30,31,30,31,31,30,31,30,31]{
        if n<length{break}n-=length;month+=1;
    }
    (format!("{year:04}-{month:02}-{:02}",n+1),minutes.rem_euclid(1440) as i32,days)
}
fn year_len(y:i32)->i64{if y%4==0&&(y%100!=0||y%400==0){366}else{365}}
fn label(w:&mut V){
    if !string(&w["text"]).is_empty(){return}
    w["text"]=json!(match num(&w["code"]).map(|v|v as i32){
        None=>"—",Some(0)=>"晴",Some(1..=3)=>"多云",Some(4..=48)=>"雾",Some(49..=57)=>"毛毛雨",
        Some(58..=67)=>"雨",Some(68..=77)=>"雪",Some(78..=82)=>"阵雨",Some(83..=86)=>"阵雪",_=>"雷雨"
    })
}
fn fmt(m:i32)->String{let m=m.rem_euclid(1440);format!("{:02}:{:02}",m/60,m%60)}
fn forecast(w:&mut V,at:u64){
    let offset=num(&w["utcMinutes"]).unwrap_or(0.).clamp(-1440.,1440.) as i32;
    let (today,time,day)=calendar(at,offset);
    let clock_key=format!("{today}T{}",fmt(time));
    let days:Vec<_>=list(&w["days"]).iter().filter(|d|string(&d["d"])>=today.as_str()).take(7).cloned().map(|mut d|{
        label(&mut d);
        let date=string(&d["d"]);
        let key=(0..16).find(|n|calendar(at+n*86400000,offset).0==date).unwrap_or(0);
        d["weekday"]=json!(["周日","周一","周二","周三","周四","周五","周六"][(day+4+key as i64).rem_euclid(7) as usize]);
        d["date"]=d["d"].clone();d
    }).collect();
    let hours:Vec<_>=list(&w["hourly"]).iter().filter_map(|h|{
        let t:String=string(&h["time"]).replace('/',"-").replace(' ',"T").chars().take(16).collect();
        if t.len()!=16||t<clock_key||h["temp"].is_null()||!t.bytes().enumerate().all(|(i,c)|match i{4|7=>c==b'-',10=>c==b'T',13=>c==b':',_=>c.is_ascii_digit()}){return None}
        let mut h=h.clone();h["time"]=json!(t);label(&mut h);Some(h)
    }).take(12).collect();
    w["days"]=V::Array(days);
    w["hourly"]=V::Array(hours);
    label(w);
    for key in ["sunrise","sunset","windDir","pressure","uv","feelsLike"]{
        if w[key].is_null(){w[key]=V::Null}
    }
    w["isDay"]=json!((360..1080).contains(&time));
    if w["utcMinutes"].is_null(){return}
    let events=|stamp:u64|->Option<(i32,i32)>{
        let (date,_,days)=calendar(stamp,offset);
        if let Some(row)=list(&w["astronomy"]).iter().find(|a|a["date"]==date){
            if let (Some(r),Some(s))=(clock(string(&row["rise"])),clock(string(&row["set"]))){
                if s>r{return Some((r,s))}
            }
        }
        let (lat,lon)=(num(&w["lat"])?,num(&w["lon"])?);
        if lat.abs()>90.||lon.abs()>180.{return None}
        let year=date[..4].parse::<i32>().ok()?;
        let idx=days-(1970..year).map(year_len).sum::<i64>();
        let g=std::f64::consts::TAU*idx as f64/year_len(year) as f64;
        let eq=229.18*(0.000075+0.001868*g.cos()-0.032077*g.sin()-0.014615*(2.*g).cos()-0.040849*(2.*g).sin());
        let dec=0.006918-0.399912*g.cos()+0.070257*g.sin()-0.006758*(2.*g).cos()+0.000907*(2.*g).sin()-0.002697*(3.*g).cos()+0.00148*(3.*g).sin();
        let lat=lat.to_radians();
        let angle=(90.833f64.to_radians().cos()-lat.sin()*dec.sin())/(lat.cos()*dec.cos());
        if angle.abs()>1.{return Some(if angle<0.{(0,1440)}else{(0,0)})}
        let span=4.*angle.acos().to_degrees();
        let noon=720.-4.*lon-eq+offset as f64;
        Some(((noon-span).round() as i32,(noon+span).round() as i32))
    };
    let Some((rise,set))=events(at)else{return};
    let lit=(rise..set).contains(&time);
    if (rise,set)==(0,0)||(rise,set)==(0,1440){
        w["sunrise"]=json!("—");w["sunset"]=json!("—");w["label"]=json!(if lit{"极昼"}else{"极夜"});
        w["progress"]=json!(i32::from(lit));w["isDay"]=json!(lit);return
    }
    let wait=if time<rise{rise-time}else if lit{set-time}else{1440+events(at+86400000).map_or(rise,|t|t.0)-time};
    let duration=if wait<60{format!("{wait} 分钟")}else{format!("{} 小时 {} 分钟",wait/60,wait%60)};
    w["label"]=json!(format!("距日{} {duration}",if lit{"落"}else{"出"}));
    w["isDay"]=json!(lit);
    w["sunrise"]=json!(fmt(rise));w["sunset"]=json!(fmt(set));
    w["progress"]=json!(((time-rise) as f64/(set-rise) as f64).clamp(0.,1.));
}
// Only fill gaps in the visible six hours. A station's current conditions,
// daily forecasts and existing hourly values always win. See assets/weather.js.
fn complete_station_hours(get:&Get,w:&mut V,at:u64){
    if w["source"]!="cma" {return}
    let (Some(lat),Some(lon))=(num(&w["lat"]),num(&w["lon"])) else{return};
    if lat.abs()>90. || lon.abs()>180. || (lat==0. && lon==0.) {return}
    // Use the same local-minute cutoff as forecast(), including at midnight.
    let start=(at/60_000).div_ceil(60)*3_600_000;
    let slots:[String;12]=std::array::from_fn(|i|{
        let (date,time,_)=calendar(start+i as u64*3_600_000,480);
        format!("{date}T{}",fmt(time))
    });
    let primary=list(&w["hourly"]);
    let has=|t:&String|primary.iter().any(|h|h["time"]==*t);
    if slots[..6].iter().all(has){return}
    let Some(r)=get(&format!("https://api.open-meteo.com/v1/forecast?latitude={lat}&longitude={lon}&timezone=Asia%2FShanghai&forecast_hours=13&hourly=temperature_2m,weather_code,precipitation_probability,precipitation")) else{return};
    if r["utc_offset_seconds"]!=28800 {return}
    let mut hours=primary.to_vec();
    for mut h in meteo_hours(&r["hourly"]){
        let Some(t)=h["time"].as_str() else{continue};
        if !h["temp"].is_number() || !slots.iter().any(|s|s==t) || hours.iter().any(|v|v["time"]==t){continue}
        h["source"]=json!("openmeteo");
        label(&mut h);
        hours.push(h);
    }
    if hours.len()==primary.len(){return}
    hours.sort_by(|a,b|string(&a["time"]).cmp(string(&b["time"])));
    hours.truncate(12);
    w["hourly"]=V::Array(hours);
}
pub(super) fn load(source:&str,city:&str)->V{
    let start=Instant::now();
    let get=|url:&str|if start.elapsed().as_secs()<36{super::fetch(url)}else{None};
    let result=provider(&get,source,&query(city),now());
    let at=now();
    let mut w=match result{
        Some(V::Null)=>json!({"err":format!("未找到城市「{city}」")}),
        Some(mut w)=>{forecast(&mut w,at);complete_station_hours(&get,&mut w,at);w}
        None=>json!({"err":"天气获取失败，稍后重试"})
    };
    if w["city"].is_null(){w["city"]=json!(city)}
    w["q"]=json!(city);w["at"]=json!(at);w
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn national_station_and_daily(){
        let q=query("北京市朝阳区");
        assert_eq!(q.core,"朝阳");
        let get=|url:&str| Some(if url.contains("autocomplete"){
            json!({"data":["bad?x|朝阳|北京|中国","123|朝阳|北京|中国|116|39"]})
        }else{
            assert!(url.ends_with("=123"));
            json!({"data":{"location":{"path":"北京"},"now":{"temperature":"3","windSpeed":"2","weatherCode":"07","humidity":9999},"daily":[{"date":"1970/01/01","high":"8","low":"1","dayCode":2,"sunrise":"06:30","sunset":"17:30"}]}})
        });
        let mut w=provider(&get,"cma",&q,0).unwrap();
        forecast(&mut w,0);
        assert_eq!(w["code"],61);assert_eq!(w["hum"],V::Null);assert_eq!(w["wind"],7.2);
        assert_eq!(w["days"][0]["weekday"],"周四");assert_eq!(w["sunrise"],"06:30");
    }
    #[test]
    fn cma_supplements_only_missing_future_hours(){
        // 23:30 in Shanghai. Yesterday's temperature is never a forecast.
        let at=55_800_000;
        let mut w=json!({"source":"cma","utcMinutes":480,"lat":31.19,"lon":121.43,
            "temp":5,"days":[{"d":"1970-01-01","min":2,"max":9}],
            "hourly":[{"time":"1970/01/01 23:00","temp":7},{"time":"1970/01/02 01:00","temp":0,"code":0},
                {"time":"1970/01/02 03:00","temp":null}]});
        forecast(&mut w,at);
        let original=w.clone();
        for response in [None,Some(json!({"utc_offset_seconds":0,"hourly":{"time":["1970-01-02T00:00"],"temperature_2m":[20]}})),
                         Some(json!({"utc_offset_seconds":28800,"hourly":{"time":["1970-01-02T00:00"],"temperature_2m":[9999]}}))]{
            complete_station_hours(&|_|response.clone(),&mut w,at);
            assert_eq!(w,original);
        }
        let calls=std::cell::Cell::new(0);
        complete_station_hours(&|url|{
            calls.set(calls.get()+1);
            assert!(url.starts_with("https://api.open-meteo.com/v1/forecast?latitude=31.19&longitude=121.43&timezone=Asia%2FShanghai&forecast_hours=13&"));
            let time:Vec<_>=(0..12).rev().map(|h|format!("1970-01-02T{h:02}:00"))
                .chain(["1970-01-01T23:00".into(),"1970-01-02T00:00".into()]).collect();
            Some(json!({"utc_offset_seconds":28800,"hourly":{"time":time,"temperature_2m":vec![-2;14],
                "weather_code":vec![3;14],"precipitation_probability":vec![0;14],"precipitation":vec![0.5;14]}}))
        },&mut w,at);
        assert_eq!(calls.get(),1);
        assert_eq!(list(&w["hourly"]).len(),12);
        assert_eq!(w["hourly"][0]["time"],"1970-01-02T00:00");
        assert_eq!(w["hourly"][0]["precipProb"],0.);
        assert_eq!(w["hourly"][0]["precipMm"],0.5);
        assert_eq!(w["hourly"][0]["text"],"多云");
        assert_eq!(w["hourly"][0]["source"],"openmeteo");
        assert_eq!(w["hourly"][1],original["hourly"][0]);
        assert_eq!(w["hourly"][11]["time"],"1970-01-02T11:00");
        for k in ["days","source","temp","sunrise","sunset"]{assert_eq!(w[k],original[k]);}
        complete_station_hours(&|_|panic!("six complete slots must not trigger a request"),&mut w,at);
        let mut unknown=original;
        unknown["lon"]=V::Null;
        complete_station_hours(&|_|panic!("missing station coordinates"),&mut unknown,at);
    }
    #[test]
    #[ignore = "live CMA/NMC and Open-Meteo access"]
    fn shanghai_live_hours(){
        let w=load("cma","上海");
        assert_eq!(w["source"],"cma");
        assert!(w["temp"].is_number());
        assert_eq!(list(&w["days"]).len(),7);
        let hours=list(&w["hourly"]);
        assert!(hours.len()>=6 && hours.len()<=12);
        assert!(hours.windows(2).all(|p|string(&p[0]["time"])<string(&p[1]["time"])));
        assert!(hours[..6].iter().all(|h|h["code"].is_number()&&h["temp"].is_number()));
        println!("{} days, {} hours, {} supplemented, visible {} - {}",list(&w["days"]).len(),hours.len(),
            hours.iter().filter(|h|h["source"]=="openmeteo").count(),hours[0]["time"],hours[5]["time"]);
    }
    #[test]
    fn international_providers(){
        let get=|url:&str|Some(if url.contains("geocoding"){
            json!({"results":[{"name":"Tokyo","latitude":35,"longitude":139,"country_code":"JP"}]})
        }else if url.contains("wttr.in"){
            json!({"current_condition":[{"temp_C":"17","weatherCode":"386","observation_time":"01:00 AM","localObsDateTime":"2026-12-20 10:00 AM"}]})
        }else{
            json!({"current":{"temperature_2m":17},"daily":{"time":["1970-01-01"]},"hourly":{"time":["1970-01-01T01:00"],"weather_code":[3],"temperature_2m":[7]}})
        });
        let q=query("东京");
        let mut w=provider(&get,"openmeteo",&q,0).unwrap();
        forecast(&mut w,0);
        assert_eq!(w["city"],"东京");assert_eq!(w["hourly"][0]["text"],"多云");
        let w=provider(&get,"wttr",&q,0).unwrap();
        assert_eq!(w["code"],95);assert_eq!(w["utcMinutes"],540.);
        assert_eq!(calendar(1709164800000,0).0,"2024-02-29");
    }
}
