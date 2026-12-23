//! File I/O is short-lived. Dialogs, revision checks and state commits stay on the host.
use super::{App,Event};
use crate::{config,native};
use serde_json::{json,Value};
use std::{io,thread};

#[derive(Clone,Copy)]
struct Request { owner:u64, id:u64, revision:u64, export:bool }
enum Stage {
    Confirm(config::PendingImport),
    Apply(Value,config::ImportedLyrics),
    Saved,
}
pub struct Completed(Request,io::Result<Stage>);

impl App {
    pub(crate) fn start_backup(&mut self,owner:u64,id:u64,export:bool,full:bool){
        let req=Request{owner,id,revision:self.revision,export};
        if self.backup.is_some(){
            self.send("cc","relay:feedback",json!("正在处理另一份备份，请稍后重试"));
            self.reply("cc",owner,id,json!(false));
            return
        }
        let hwnd=self.panes["cc"].window.0;
        let Some(path)=native::pick(hwnd,export,false,"config").into_iter().next() else {
            self.reply("cc",owner,id,Value::Null);
            return
        };
        if export {
            let (profile,state)=(self.profile.clone(),self.state.clone());
            self.backup_job(req,move||config::export(&path,&profile,&state,full).map(|_|Stage::Saved));
        } else {
            let width=self.width();
            self.backup_job(req,move||config::read_import(&path,width).map(Stage::Confirm));
        }
    }

    fn backup_job(&mut self,req:Request,work:impl FnOnce()->io::Result<Stage> + Send + 'static){
        let bus=self.bus.clone();
        match thread::Builder::new().name("config-backup".into()).spawn(move||{
            let result=std::panic::catch_unwind(std::panic::AssertUnwindSafe(work))
                .unwrap_or_else(|_|Err(io::Error::other("处理备份失败")));
            bus.send(Event::Backup(Box::new(Completed(req,result))));
        }){
            Ok(job)=>self.backup=Some(job),
            Err(e)=>self.backup_finished(Completed(req,Err(e))),
        }
    }

    pub(super) fn backup_finished(&mut self,Completed(req,result):Completed){
        self.backup.take();
        let Some(pane)=self.panes.get("cc").filter(|p|p.serial==req.owner) else{return};
        let hwnd=pane.window.0;
        let result=if !req.export && req.revision!=self.revision {
            Err(io::Error::other("读取期间配置有变化，请重新导入"))
        } else {result};
        let result=match result {
            Ok(Stage::Confirm(plan))=>match plan.confirm(hwnd) {
                Ok(())=>{
                    let (profile,isolated)=(self.profile.clone(),self.isolated);
                    self.backup_job(req,move||plan.extract(&profile,isolated).map(|(s,l)|Stage::Apply(s,l)));
                    return
                }
                Err(e)=>Err(e),
            },
            Ok(Stage::Apply(mut next,lyrics))=>{
                if crate::mailbox::import_config(&mut next,&self.state["island"]["mailboxes"]).is_err(){
                    Err(io::Error::other("邮箱配置无效，原绑定已保留"))
                }else{
                    self.assets.refresh(&self.profile,&mut next);
                    crate::widgets::reset_consent(&mut next);
                    let old=std::mem::replace(&mut self.state,next);
                    let saved=self.commit(old,"",true);
                    if saved {
                        self.undo.clear();
                        self.services.mail.finish_import(&self.state["island"]["mailboxes"]);
                        if let Err(e)=lyrics.install(&self.profile){
                            self.send("cc","relay:feedback",json!(format!("配置已恢复，部分歌词未能恢复，{e}")));
                        }
                    }
                    Ok(saved)
                }
            }
            Ok(Stage::Saved)=>Ok(true),
            Err(e)=>Err(e),
        };
        let saved=result.unwrap_or_else(|e|{
            let label=if req.export{"备份未保存"}else{"配置未导入"};
            self.send("cc","relay:feedback",json!(format!("{label}，{e}")));
            false
        });
        self.reply("cc",req.owner,req.id,json!(saved));
    }
}
