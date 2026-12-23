//! User-initiated preparation of the private, uninstalled Google CLI.
use super::{codex::{ordinary,verified},http};
use crate::config::{now,string};
use http::GoogleTool;
use serde_json::{json,Value};
use std::{fs::{self,OpenOptions},io::Write,path::Path,ptr::{null,null_mut}};
use windows_sys::Win32::Security::Cryptography::*;

type Result<T>=std::result::Result<T,&'static str>;
const INVALID:&str="Google 发布清单无效";
const HASH:&str="Google 工具校验失败，未保存";
const IO:&str="无法写入星叙查询工具目录";
struct Digest(BCRYPT_HASH_HANDLE);
impl Drop for Digest{fn drop(&mut self){unsafe{BCryptDestroyHash(self.0);}}}
impl Digest{
    fn new()->Result<Self>{
        let mut h=null_mut();
        if unsafe{BCryptCreateHash(BCRYPT_SHA512_ALG_HANDLE,&mut h,null_mut(),0,null(),0,0)}<0{return Err(HASH)}
        Ok(Self(h))
    }
    fn add(&self,data:&[u8])->Result<()>{
        if unsafe{BCryptHashData(self.0,data.as_ptr(),data.len() as u32,0)}<0{return Err(HASH)}
        Ok(())
    }
    fn finish(self)->Result<String>{
        let mut out=[0u8;64];
        if unsafe{BCryptFinishHash(self.0,out.as_mut_ptr(),64,0)}<0{return Err(HASH)}
        Ok(out.iter().map(|v|format!("{v:02x}")).collect())
    }
}
fn manifest(v:&Value)->Result<(&str,&str)>{
    let path=string(&v["url"]).strip_prefix("https://storage.googleapis.com").ok_or(INVALID)?;
    let version=path.strip_prefix("/antigravity-public/antigravity-cli/")
        .and_then(|s|s.strip_suffix("/windows-x64/cli_windows_x64.exe")).ok_or(INVALID)?;
    let hash=string(&v["sha512"]);
    if version.is_empty()||version.contains("..")||!version.bytes().all(|b|b.is_ascii_digit()||b".-".contains(&b))||
       hash.len()!=128||!hash.bytes().all(|b|b.is_ascii_hexdigit()){return Err(INVALID)}
    Ok((path,hash))
}
fn release(stop:&dyn Fn()->bool)->Result<Value>{
    let mut bytes=Vec::new();
    http::google_tool(GoogleTool::Manifest,stop,|data|{bytes.extend_from_slice(data);Ok(())})?;
    let v:Value=serde_json::from_slice(&bytes).map_err(|_|INVALID)?;
    manifest(&v)?;
    Ok(v)
}
fn free(root:&Path)->Option<u64>{
    let mut available=0u64;
    let ok=unsafe{windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(
        crate::native::wide(root).as_ptr(),&mut available,null_mut(),null_mut())};
    (ok!=0).then_some(available)
}
fn previous(root:&Path)->Result<u64>{
    let dir=root.join("QuotaTools");
    if dir.exists()&&!ordinary(&dir,true){return Err(IO)}
    let path=dir.join("agy.exe");
    if !path.exists(){return Ok(0)}
    if !ordinary(&path,false){return Err(IO)}
    Ok(path.metadata().map_err(|_|IO)?.len())
}
// Only the manifest and HEAD response are retrieved before the user confirms.
pub(super) fn plan(root:&Path,stop:&dyn Fn()->bool)->Result<Value>{
    let v=release(stop)?;
    let (path,hash)=manifest(&v)?;
    let size=http::google_tool(GoogleTool::Size(path),stop,|_|Err(INVALID))?;
    let version=string(&v["version"]);
    if version.is_empty()||version.len()>32||!version.bytes().all(|b|b.is_ascii_digit()||b==b'.'){return Err(INVALID)}
    Ok(json!({"ok":true,"bytes":size,"previous":previous(root)?,"available":free(root),"version":version,"sha512":hash}))
}
fn approved(v:&Value,consent:&Value,old:u64,space:Option<u64>)->Result<u32>{
    let (_,hash)=manifest(v)?;
    let size=consent["bytes"].as_u64().filter(|n|(1..=512*1024*1024).contains(n)).ok_or("请先确认下载大小")?;
    if consent["sha512"]!=hash||consent["version"]!=v["version"]||consent["previous"]!=old{
        return Err("版本或本地文件已变化，请重新确认下载")
    }
    if space.is_some_and(|free|free<size){return Err("磁盘可用空间不足，未下载")}
    Ok(size as u32)
}
pub(super) fn prepare(root:&Path,stop:&dyn Fn()->bool,consent:&Value)->Result<()>{
    if !consent.is_object(){return Err("请先确认下载大小")}
    let v=release(stop)?;
    let (path,hash)=manifest(&v)?;
    let size=approved(&v,consent,previous(root)?,free(root))?;
    let dir=root.join("QuotaTools");
    if fs::create_dir(&dir).is_err()&&!ordinary(&dir,true){return Err(IO)}
    let dest=dir.join("agy.exe");
    if dest.exists()&&!ordinary(&dest,false){return Err(IO)}
    let tmp=dir.join(format!("download-{}-{}.exe",std::process::id(),now()));
    let file=OpenOptions::new().create_new(true).write(true).open(&tmp).map_err(|_|IO)?;
    let res=(||{
        let mut file=file;
        let digest=Digest::new()?;
        http::google_tool(GoogleTool::Download(path,size),stop,|chunk|{
            file.write_all(chunk).map_err(|_|IO)?;
            digest.add(chunk)
        })?;
        if !digest.finish()?.eq_ignore_ascii_case(hash){return Err(HASH)}
        file.sync_all().map_err(|_|IO)?;
        drop(file);
        let signed=verified(&tmp,&["Google LLC"]).ok_or("无法验证 Google 发布者签名，未保存")?;
        if stop(){return Err("已取消")}
        drop(signed);
        fs::rename(&tmp,&dest).map_err(|_|IO)
    })();
    if res.is_err(){let _=fs::remove_file(tmp);}
    res
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn only_official_download_and_known_hash(){
        let d=Digest::new().unwrap();
        d.add(b"a").unwrap();d.add(b"bc").unwrap();
        let hash=d.finish().unwrap();
        assert_eq!(hash,concat!("ddaf35a193617abacc417349ae20413112e6fa4e89a97ea20a9eeee64b55d39a",
          "2192992a274fc1a836ba3c23a3feebbd454d4423643ce80e2a9ac94fa54ca49f"));
        let mut v=serde_json::json!({"url":"https://storage.googleapis.com/antigravity-public/antigravity-cli/1.6.1-5833254750781440/windows-x64/cli_windows_x64.exe","sha512":hash});
        assert!(manifest(&v).is_ok());
        v["url"]=Value::String("https://storage.googleapis.com.example.org/test.exe".into());
        assert!(manifest(&v).is_err());
        assert!(http::google_tool(GoogleTool::Size("/other"),&||false,|_|Ok(())).is_err());
    }
    #[test]
    fn checks_price_in_bytes_before_writing(){
        let hash="b".repeat(128);
        let release=json!({"url":"https://storage.googleapis.com/antigravity-public/antigravity-cli/1.6.1-5833254750781440/windows-x64/cli_windows_x64.exe","version":"1.6.1","sha512":hash});
        let mut plan=json!({"version":"1.6.1","sha512":hash,"bytes":325098784,"previous":1234});
        assert_eq!(approved(&release,&plan,1234,Some(330000000)),Ok(325098784));
        assert!(approved(&release,&plan,1234,Some(100)).is_err());
        assert!(approved(&release,&plan,0,None).is_err());
        assert!(approved(&release,&Value::Null,0,None).is_err());
        plan["sha512"]=json!("a".repeat(128));
        assert!(approved(&release,&plan,1234,None).is_err());
    }
    #[test]
    #[ignore="requests only Google's public manifest and HEAD metadata"]
    fn live_google_metadata_only(){
        let p=plan(&std::env::temp_dir(),&||false).unwrap();
        assert!(p["bytes"].as_u64().unwrap()>0);
        println!("{} bytes, version {}",p["bytes"],p["version"]);
    }
}
