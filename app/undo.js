// 移除操作只保留被删的条目和插入位置。撤销时合并到此刻的配置。
class Undo {
  constructor(expired){this.actions=new Map();this.expired=expired;}
  remember(owner,restore){
    const token=require('crypto').randomUUID(),until=Date.now()+5000;
    const timer=setTimeout(()=>this.forget(token),5000);
    this.actions.set(token,{owner,restore,until,timer});
    return token;
  }
  forget(token){
    const entry=this.actions.get(token);if(!entry)return;
    clearTimeout(entry.timer);this.actions.delete(token);this.expired();
  }
  restore(owner,token){
    const entry=this.actions.get(token);
    if(!entry||entry.owner!==owner||Date.now()>=entry.until)return false;
    entry.restore();this.forget(token);return true;
  }
  holds(owner){return [...this.actions.values()].some(e=>e.owner===owner);}
  clear(){for(const token of this.actions.keys())this.forget(token);}
}
function takeEntries(list,predicate,resolve,identity,limit=Infinity){
  const removed=[];
  for(let i=list.length-1;i>=0;i--){
    if(predicate(list[i],i))removed.unshift({index:i,value:list.splice(i,1)[0]});
  }
  if(!removed.length)return null;
  return ()=>{
    const target=resolve();if(!target)return;
    for(const {index,value} of removed){
      if(target.length>=limit)break;
      if(identity&&target.some(v=>identity(v)===identity(value)))continue;
      target.splice(Math.min(index,target.length),0,value);
    }
  };
}
module.exports={Undo,takeEntries};
