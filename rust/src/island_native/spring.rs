//! Solves y'' + 2*a*y' + (a² + b²)*y = 0 where y = x - target.
//! All samples are relative to the last input event, never the last frame.
use std::time::Duration;
use windows_sys::Win32::UI::WindowsAndMessaging::{SystemParametersInfoW,SPI_GETCLIENTAREAANIMATION};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Motion {
    pub(super) reduced: bool,
    pub fusion: f64,
}

impl Motion {
    pub fn new(reduced: bool, fusion_percent: u64) -> Self {
        Self { reduced, fusion: if reduced { 0.0 } else { fusion_percent.min(100) as f64 / 100.0 } }
    }

    // Read on initialization and WM_SETTINGCHANGE, never on the frame path.
    pub fn system(fusion_percent: u64) -> Self {
        let mut enabled = 0i32;
        let ok = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&mut enabled as *mut i32).cast(), 0) };
        Self::new(ok == 0 || enabled == 0, fusion_percent)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sample {
    pub x: f64,
    pub v: f64,
    pub settled: bool,
}

#[derive(Clone, Copy)]
pub struct Spring {
    start: Duration,
    x: f64,
    v: f64,
    goal: f64,
    motion: Motion,
}

impl Spring {
    pub fn new(x: f64, motion: Motion) -> Self {
        let x=if x.is_finite(){x}else{0.0};
        Self {start:Duration::ZERO,x,v:0.0,goal:x,motion}
    }

    pub fn retarget(&mut self, now: Duration, goal: f64, motion: Motion) {
        if !goal.is_finite() || now < self.start || (goal == self.goal && motion == self.motion) {return;}
        let Sample{x,v,..}=self.sample(now);
        *self=Self {start:now,x,v,goal,motion};
    }

    pub fn sample(&self, now: Duration) -> Sample {
        let dt=now.saturating_sub(self.start).as_secs_f64();
        let y=self.x-self.goal;
        let resting=Sample{x:self.goal,v:0.0,settled:true};
        if y==0.0 && self.v==0.0 {return resting;}
        if dt==0.0 {return Sample{x:self.x,v:self.v,settled:false};}
        // b = 0 is the analytic critical limit of sin(b*t)/b.
        let (a,b):(f64,f64)=if self.motion.reduced {(60.0,0.0)}else{(20.0,18.0)};
        let (s,c)=if b==0.0 {(dt,1.0)}else{
            let (sin,cos)=(b*dt).sin_cos();
            (sin/b,cos)
        };
        let decay=(-a*dt).exp();
        let offset=decay*(y*c+(self.v+a*y)*s);
        let v=decay*(self.v*c-(a*self.v+(a*a+b*b)*y)*s);
        // The damped oscillator's energy decreases monotonically, including at
        // turning points. Do not stop just because velocity crossed zero.
        if v*v+(a*a+b*b)*offset*offset < 1e-6 {return resting;}
        Sample{x:self.goal+offset,v,settled:false}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn ms(t:u64)->Duration {Duration::from_millis(t)}

    #[test]
    fn same_position_and_velocity_at_shared_times() {
        let motion=Motion::new(false,100);
        let trajectory=|hz:u64| {
            let mut spring=Spring::new(40.0,motion);
            spring.retarget(ms(0),420.0,motion);
            let mut samples=vec![];
            for i in 0..=hz {
                let sample=spring.sample(Duration::from_secs_f64(i as f64/hz as f64));
                if i*15%hz==0 {samples.push(sample);}
            }
            samples
        };
        let points=trajectory(30);
        assert_eq!(points,trajectory(165));
        assert_eq!(points.last(),Some(&Sample{x:420.0,v:0.0,settled:true}));
        assert!(points.iter().any(|p|p.x>420.0));
    }

    #[test]
    fn interruption_preserves_derivative_and_position() {
        let m=Motion::new(false,100);
        let mut spring=Spring::new(0.0,m);
        spring.retarget(ms(0),320.0,m);
        let t=ms(72);
        let before=spring.sample(t);
        assert!(before.v>0.0);
        spring.retarget(t,0.0,Motion::new(true,100));
        assert_eq!(spring.sample(t),before);
        let dx=spring.sample(t+Duration::from_nanos(100)).x-before.x;
        assert!((dx/1e-7-before.v).abs()<0.1);
        for i in 73..1000 {
            let prior=spring.sample(ms(i));
            spring.retarget(ms(i),if i%2==0{300.0}else{0.0},m);
            let after=spring.sample(ms(i));
            assert_eq!((prior.x,prior.v),(after.x,after.v));
            assert!(after.x.is_finite()&&after.v.is_finite());
        }
        assert!(spring.sample(ms(2100)).settled);
    }

    #[test]
    fn reduced_motion_no_overshoot_or_liquid_bridge() {
        let m=Motion::new(true,100);
        assert_eq!(m.fusion,0.0);
        let mut spring=Spring::new(0.0,m);
        spring.retarget(ms(0),1.0,m);
        let mut previous=0.0;
        for t in 0..300 {
            let value=spring.sample(ms(t));
            assert!(value.x>=previous&&value.x<=1.0);
            previous=value.x;
        }
        assert!(spring.sample(ms(300)).settled);
    }
}
