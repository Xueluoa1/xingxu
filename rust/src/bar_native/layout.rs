use super::{Item,Result};
use windows_sys::Win32::{Foundation::HWND,Graphics::Gdi::*};

pub type Bounds=[i32;4];
pub fn place(items:&mut[Item],width:f32,height:f32,offset:[f32;2],scale:f32)->Vec<Bounds>{
    let mut left=offset[0]+8.;
    let mut right=width-offset[1]-6.;
    let h=(height-8.).clamp(0.,40.);
    for i in items.iter_mut(){
        i.h=h;
        i.y=(height-h)/2.;
        if i.left{i.x=left;left+=i.w+4.;}
    }
    for i in items.iter_mut().rev().filter(|i|!i.left){
        right-=i.w;
        i.x=right;
        right-=4.;
    }
    items.iter().map(|i|[i.x,i.y,i.x+i.w,i.y+i.h].map(|v|(v*scale).round() as i32)).collect()
}
pub fn hit(bounds:&[Bounds],x:i32,y:i32)->Option<usize>{
    bounds.iter().rposition(|&[l,t,r,b]|x>=l&&x<r&&y>=t&&y<b)
}
pub fn region(hwnd:HWND,bounds:&[Bounds])->Result<()>{
    unsafe{
        let all=CreateRectRgn(0,0,0,0);
        if all.is_null(){return Err(std::io::Error::last_os_error().into())}
        for &[l,t,r,b] in bounds{
            let item=CreateRectRgn(l,t,r,b);
            let ok=!item.is_null() && CombineRgn(all,all,item,RGN_OR)!=0;
            if !item.is_null(){DeleteObject(item);}
            if !ok{DeleteObject(all);return Err("无法构造任务栏点击区域".into())}
        }
        // Only transfer ownership of the region on success.
        if SetWindowRgn(hwnd,all,1)==0{
            let e=std::io::Error::last_os_error();
            DeleteObject(all);
            return Err(e.into())
        }
    }
    Ok(())
}

#[test]
fn dpi_offsets_and_transparent_gaps(){
    let mut items=[Item{left:true,w:80.,..Default::default()},Item{w:60.,..Default::default()},Item{w:100.,..Default::default()}];
    let b=place(&mut items,1000.,48.,[12.,14.],1.5);
    assert_eq!(b,[[30,6,150,66],[1224,6,1314,66],[1320,6,1470,66]]);
    assert_eq!(hit(&b,30,6),Some(0));
    assert_eq!(hit(&b,150,10),None);
    assert_eq!(hit(&b,1316,15),None);
    assert_eq!(hit(&b,1320,66),None);
}
