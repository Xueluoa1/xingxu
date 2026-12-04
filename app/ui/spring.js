class SpringAxis {
  constructor(value){this.pos=this.goal=value;this.vel=0;this.time=0;this.omega=28;this.zeta=1;}
  sample(now){
    const t=Math.max(0,(now-this.time)/1000),x=this.pos-this.goal,v=this.vel,w=this.omega,a=this.zeta*w;
    let u,du;
    if(Math.abs(this.zeta-1)<1e-5){
      const e=Math.exp(-w*t),b=v+w*x;u=e*(x+b*t);du=e*(b-w*(x+b*t));
    }else if(this.zeta<1){
      const k=Math.sqrt(w*w-a*a),c=Math.cos(k*t),s=Math.sin(k*t),b=(v+a*x)/k,e=Math.exp(-a*t);
      u=e*(x*c+b*s);du=e*k*(b*c-x*s)-a*u;
    }else{
      const k=Math.sqrt(a*a-w*w),r=-a+k,q=-a-k,b=(v-q*x)/(r-q);
      const fast=(x-b)*Math.exp(q*t),slow=b*Math.exp(r*t);
      u=slow+fast;du=r*slow+q*fast;
    }
    return [this.goal+u,du];
  }
  retarget(goal,now,zeta,omega=28){
    [this.pos,this.vel]=this.sample(now);Object.assign(this,{goal,time:now,zeta,omega});
  }
  impulse(dv,now){
    [this.pos,this.vel]=this.sample(now);
    this.vel+=dv;this.time=now;
  }
  settle(){this.pos=this.goal;this.vel=0;}
}
if(typeof module!=='undefined')module.exports={SpringAxis};
