//! Physical pixels. All emitted blobs share an axis of symmetry so each
//! scanline of the input region is a single interval.
#[derive(Clone,Copy,Default)]
#[repr(C,align(16))]
pub struct Scene {
    pub rects:[[f32;4];8],
    pub attrs:[[f32;4];8],
    pub panel:[f32;4], // day/night, weather code, active tab, top
    pub weather:[f32;4], // temperature fraction, sky transition, reserved
    pub params:[f32;4], // count, blend radius, scale, expansion
    pub tint:[f32;4],
}
fn rounded(x:f32,y:f32,w:f32,h:f32,r:f32)->f32{
    let dx=x.abs()-w+r;
    let dy=y.abs()-h+r;
    dx.max(dy).min(0.)+(dx.max(0.).powi(2)+dy.max(0.).powi(2)).sqrt()-r
}
fn union(a:f32,b:f32,k:f32)->f32{
    if k<=0. {return a.min(b)}
    let h=(k-(a-b).abs()).max(0.);
    a.min(b)-h*h*0.25/k
}
#[derive(Clone,Copy)]
pub struct Geometry{
    pub cx:f32,pub scale:f32,pub top:f32,pub notch:bool,pub fusion:f32,
    pub tint:[f32;4],
}
impl Geometry{
    // Both lobes are centred on the same horizontal axis. Mirror only
    // their geometry, keeping text, controls and hit boxes upright.
    pub fn side_scene(self,cy:f32,right:bool,expansion:f32,notice:f32)->Scene{
        let e=expansion.clamp(0.,1.06);
        let n=notice.clamp(0.,1.);
        let t=(e+n*(1.-e).max(0.)).min(1.);
        let s=self.scale;
        let k=self.fusion*12.*s*(1.-t).max(0.);
        let mut scene=Scene{params:[1.,k,s,e],tint:self.tint,..Default::default()};
        let width=84.+332.*e+228.*n*(1.-e).max(0.);
        let height=144.+56.*e;
        let bridge=4.*t*(1.-t).max(0.)*self.fusion;
        let mut blob=|i:usize,left:f32,w:f32,h:f32,r:f32|{
            let mid=(self.top+left+w*0.5)*s;
            scene.rects[i]=[if right {2.*self.cx-mid}else{mid},cy,w*s*0.5,h*s*0.5];
            scene.attrs[i]=[r*s,0.,1.,0.];
        };
        blob(0,0.,width,(height-32.*bridge).max(144.),30.-4.*t);
        if bridge>0. {
            // Start fully inside the capsule so the first frame has no seam.
            let w=32.+(width-32.)*t;
            let end=width-26.*(1.-t);
            blob(1,end-w,w,80.+(height-80.)*t+34.*bridge,16.+10.*t);
            scene.params[0]=2.;
        }
        scene
    }
    pub fn scene(self, expansion:f32, notice:f32)->Scene{
        let e=expansion.clamp(0.,1.06);
        let n=notice.clamp(0.,1.06);
        let mut scene=Scene{params:[0.,self.fusion*12.*self.scale*(1.-e.powi(6)).max(0.),self.scale,e],tint:self.tint,..Scene::default()};
        let mut add=|y:f32,w:f32,h:f32,r:f32,notch:bool|{
            let i=scene.params[0] as usize;
            if i>=8{return}
            scene.rects[i]=[self.cx,(self.top+y+h*0.5)*self.scale,w*self.scale*0.5,h*self.scale*0.5];
            scene.attrs[i]=[r*self.scale,if notch{10.*self.scale}else{0.},0.,0.];
            scene.params[0]+=1.;
        };
        // A smooth union moves the outer contour even before two edges touch.
        // Start secondary blobs a full blend radius inside the resting capsule.
        // This keeps the rim and shadow continuous when a spring crosses zero.
        let emerge=|v:f32|{
            let t=(v/0.16).clamp(0.,1.);
            t*t*(3.-2.*t)
        };
        let width=258.+158.*e;
        add(0.,width+44.*n,36.+(8.+52.*e)*e,if self.notch{13.+11.*e}else{18.+9.*e},self.notch);
        if e>0. {
            let b=4.*e*(1.-e).max(0.)*self.fusion;
            let t=emerge(e);
            // Match the upper wall throughout spring overshoot as well.
            let lower_width=width-94.*(1.-e).max(0.);
            add(12.-4.*t+30.*e,lower_width,12.+8.*t+142.*e,6.+4.*t+17.*e,false);
            if b>0. {add(12.+4.*t,68.+64.*b,12.+10.*t+20.*b,6.+4.*t,false);}
        }
        if n>0. {
            let t=emerge(n);
            add(12.-5.*t+46.*n,140.+156.*n,12.+8.*t+22.*n,6.+4.*t+11.*n,false);
        }
        scene
    }
}
impl Scene{
    pub fn distance(&self,x:f32,y:f32)->f32{
        let mut d=1e6;
        for i in 0..(self.params[0] as usize).min(8){
            let [cx,cy,w,h]=self.rects[i];
            let [r,a,..]=self.attrs[i];
            let (u,v)=((x-cx).abs(),y-cy);
            let mut q=rounded(u,v,w,h,r);
            if a>0. && v<0.{
                let t=v+h;
                q=if t<a {
                    let dx=(w+a-u).max(0.);
                    (-t).max(a-(dx*dx+(a-t).powi(2)).sqrt()).max(u-w-a)
                }else{(u-w).max(-t)};
            }
            d=union(d,q,self.params[1]);
        }
        d
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn side_panel_mirrors_and_keeps_anchor(){
        for scale in [1.,1.25,2.]{
            let g=Geometry{cx:244.*scale,scale,top:8.,notch:false,fusion:1.,tint:[0.;4]};
            for n in [0.,1.]{
                for step in 0..=106{
                    let e=step as f32/100.;
                    let l=g.side_scene(170.*scale,false,e,n);
                    let r=g.side_scene(170.*scale,true,e,n);
                    assert!(l.distance(10.*scale,170.*scale)<0.);
                    assert!(l.distance(2.*scale,170.*scale)>0.);
                    for x in (0..488).step_by(11){
                        let (u,v)=(x as f32*scale,126.*scale);
                        assert!((l.distance(u,v)-r.distance(g.cx*2.-u,v)).abs()<0.001);
                    }
                }
            }
        }
    }
    #[test]
    fn no_rim_jump_when_blobs_appear_or_disappear(){
        for notch in [false,true]{
            for scale in [1.,1.25,1.5,2.]{
                for fusion in [1.,0.5,0.]{
                    let g=Geometry{cx:500.,scale,top:8.,notch,fusion,tint:[0.;4]};
                    for (e,n) in [(0.00001,0.),(0.,0.00001),(0.00001,0.00001)]{
                        let rest=g.scene(0.,0.);
                        let near=g.scene(e,n);
                        for x in (0..=144).step_by(3){
                            for y in [36.,37.,39.,44.,55.,-2.,0.,1.,34.,35.]{
                                let (px,py)=(g.cx+x as f32*scale,(g.top+y)*scale);
                                let delta=(rest.distance(px,py)-near.distance(px,py)).abs();
                                assert!(delta<0.01,"rim jump {delta} at {x},{y} e={e} n={n} scale={scale}");
                            }
                        }
                    }
                    // At full extension and during overshoot the two walls
                    // must meet flush rather than forming a little ledge.
                    for e in [1.,1.01,1.03,1.06]{
                        let scene=g.scene(e,0.);
                        let x=g.cx+scene.rects[0][2];
                        for y in 34..145{
                            let d=scene.distance(x,(g.top+y as f32)*scale);
                            assert!(d.abs()<0.005,"side ledge {d} at {e},{y}");
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn shape_and_bridge(){
        let g=Geometry{cx:244.,scale:1.,top:0.,notch:true,fusion:1.,tint:[0.;4]};
        let s=g.scene(0.,0.);
        assert!(s.distance(378.,0.5)<=0. && s.distance(378.,5.)>0.);
        assert!(s.distance(244.,37.)>0.);
        for i in 0..101{
            let s=g.scene(i as f32/100.,0.);
            assert!(s.distance(244.,18.)<0.);
            for y in 0..210{
                let mut prev=s.distance(244.,y as f32);
                for x in 1..240{
                    let d=s.distance(244.+x as f32,y as f32);
                    assert!(d>=prev-0.0001);
                    prev=d;
                }
            }
        }
        assert!(g.scene(1.,0.).distance(244.,170.)<0.);
        assert!(g.scene(0.,1.).distance(244.,45.)>0.);
        assert_eq!(union(0.,0.,0.),0.);
        assert!(union(0.,0.,8.)<0.);
    }
}
