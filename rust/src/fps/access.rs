use crate::{config, native::wide, taskbar::binary};
use base64::{engine::general_purpose::STANDARD, Engine};
use std::{
    fs,
    io::{self, Read, Write},
    mem::{size_of, zeroed},
    net::{Ipv4Addr, TcpListener, TcpStream},
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    path::PathBuf,
    ptr, thread,
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::*,
    NetworkManagement::{IpHelper::*, NetManagement::*},
    Security::*,
    System::{SystemInformation::GetSystemDirectoryW, Threading::*},
    UI::{Shell::*, WindowsAndMessaging::SW_HIDE},
};

fn sys_dir() -> io::Result<PathBuf> {
    let mut buf = [0u16; 32768];
    let n = unsafe { GetSystemDirectoryW(buf.as_mut_ptr(), buf.len() as u32) } as usize;
    if n == 0 || n >= buf.len() {
        return Err(io::Error::last_os_error());
    }
    Ok(PathBuf::from(String::from_utf16_lossy(&buf[..n])))
}
struct Account {
    token_user: Vec<usize>,
    group: String,
}
impl Account {
    fn current() -> io::Result<Self> {
        unsafe {
            let mut token = ptr::null_mut();
            if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
                return Err(io::Error::last_os_error());
            }
            let token = OwnedHandle::from_raw_handle(token);
            let mut len = 0;
            GetTokenInformation(
                token.as_raw_handle(),
                TokenUser,
                ptr::null_mut(),
                0,
                &mut len,
            );
            let mut data = vec![0usize; (len as usize).div_ceil(size_of::<usize>())];
            if GetTokenInformation(
                token.as_raw_handle(),
                TokenUser,
                data.as_mut_ptr().cast(),
                len,
                &mut len,
            ) == 0
            {
                return Err(io::Error::last_os_error());
            }
            let mut sid = [0usize; 16];
            let mut bytes = std::mem::size_of_val(&sid) as u32;
            if CreateWellKnownSid(
                WinBuiltinPerfLoggingUsersSid,
                ptr::null_mut(),
                sid.as_mut_ptr().cast(),
                &mut bytes,
            ) == 0
            {
                return Err(io::Error::last_os_error());
            }
            Ok(Self {
                token_user: data,
                group: account_name(sid.as_mut_ptr().cast())?.1,
            })
        }
    }
    fn sid(&self) -> PSID {
        unsafe { (*(self.token_user.as_ptr() as *const TOKEN_USER)).User.Sid }
    }
    fn member(&self) -> bool {
        unsafe {
            let mut resume = 0;
            let group = wide(&self.group);
            loop {
                let (mut buffer, mut read, mut count) = (ptr::null_mut(), 0, 0);
                let rc = NetLocalGroupGetMembers(
                    ptr::null(),
                    group.as_ptr(),
                    0,
                    &mut buffer,
                    65536,
                    &mut read,
                    &mut count,
                    &mut resume,
                );
                let mut found = false;
                if !buffer.is_null() {
                    if rc == 0 || rc == ERROR_MORE_DATA {
                        let members = std::slice::from_raw_parts(
                            buffer.cast::<LOCALGROUP_MEMBERS_INFO_0>(),
                            read as usize,
                        );
                        found = members
                            .iter()
                            .any(|m| EqualSid(self.sid(), m.lgrmi0_sid) != 0);
                    }
                    NetApiBufferFree(buffer.cast());
                }
                if found || rc != ERROR_MORE_DATA {
                    return found;
                }
            }
        }
    }
}
unsafe fn account_name(sid: PSID) -> io::Result<(String, String)> {
    let (mut nl, mut dl, mut kind) = (0, 0, 0);
    LookupAccountSidW(
        ptr::null(),
        sid,
        ptr::null_mut(),
        &mut nl,
        ptr::null_mut(),
        &mut dl,
        &mut kind,
    );
    let (mut name, mut domain) = (vec![0u16; nl as usize], vec![0u16; dl as usize]);
    if LookupAccountSidW(
        ptr::null(),
        sid,
        name.as_mut_ptr(),
        &mut nl,
        domain.as_mut_ptr(),
        &mut dl,
        &mut kind,
    ) == 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok((
        String::from_utf16_lossy(&domain[..dl as usize]),
        String::from_utf16_lossy(&name[..nl as usize]),
    ))
}
pub fn permission() -> &'static str {
    if super::permitted() {
        "group"
    } else if Account::current().is_ok_and(|a| a.member()) {
        "pending_relogin"
    } else {
        "none"
    }
}

#[derive(Clone, Copy)]
pub enum Action {
    Grant,
    Helper,
}
pub enum Authorized {
    Grant,
    Helper(TcpStream),
}
fn bootstrap(port: u16, nonce: &windows::core::GUID) -> String {
    let script = include_str!("bootstrap.ps1")
        .replace("@COLLECTOR@", include_str!("collector.cs"))
        .replace("@PORT@", &port.to_string())
        .replace("@NONCE@", &format!("{nonce:?}"));
    encoded(&script)
}
fn encoded(script: &str) -> String {
    let utf16 = script
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect::<Vec<_>>();
    format!(
        "-NoLogo -NoProfile -NonInteractive -EncodedCommand {}",
        STANDARD.encode(utf16)
    )
}
fn grant_args(a: &Account) -> io::Result<String> {
    let (domain, name) = unsafe { account_name(a.sid())? };
    if [&a.group, &domain, &name]
        .iter()
        .any(|v| v.is_empty() || v.starts_with('/') || v.contains(['"', '\r', '\n']))
    {
        return Err(config::invalid("无法识别当前 Windows 登录账户"));
    }
    Ok(format!(
        "localgroup \"{}\" \"{}\\{}\" /add",
        a.group, domain, name
    ))
}
fn launch(action: Action, parameters: &str) -> io::Result<OwnedHandle> {
    let dir = sys_dir()?;
    let exe = match action {
        Action::Grant => dir.join("net.exe"),
        Action::Helper => dir.join("WindowsPowerShell/v1.0/powershell.exe"),
    };
    let exe = wide(exe);
    let dir = wide(dir);
    let args = wide(parameters);
    let verb = wide("runas");
    if args.len() >= 32767 {
        return Err(config::invalid("采集器启动参数过长"));
    }
    unsafe {
        let initialized = windows::Win32::System::Com::CoInitializeEx(
            None,
            windows::Win32::System::Com::COINIT_APARTMENTTHREADED,
        )
        .is_ok();
        let mut info: SHELLEXECUTEINFOW = zeroed();
        info.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
        info.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC;
        info.lpVerb = verb.as_ptr();
        info.lpFile = exe.as_ptr();
        info.lpParameters = args.as_ptr();
        info.lpDirectory = dir.as_ptr();
        info.nShow = SW_HIDE;
        let res = if ShellExecuteExW(&mut info) == 0 || info.hProcess.is_null() {
            Err(io::Error::last_os_error())
        } else {
            Ok(OwnedHandle::from_raw_handle(info.hProcess))
        };
        if initialized {
            windows::Win32::System::Com::CoUninitialize();
        }
        res
    }
}
fn peer_is(stream: &TcpStream, pid: u32) -> io::Result<bool> {
    let client = stream.peer_addr()?;
    let server = stream.local_addr()?;
    if !client.ip().is_loopback() || !server.ip().is_loopback() {
        return Ok(false);
    }
    unsafe {
        let mut len = 0;
        let mut rows = Vec::<u32>::new();
        loop {
            let rc = GetExtendedTcpTable(
                if rows.is_empty() {
                    ptr::null_mut()
                } else {
                    rows.as_mut_ptr().cast()
                },
                &mut len,
                0,
                2,
                TCP_TABLE_OWNER_PID_ALL,
                0,
            );
            if rc == ERROR_INSUFFICIENT_BUFFER {
                rows.resize((len as usize).div_ceil(4), 0);
                continue;
            }
            if rc != 0 {
                return Err(io::Error::from_raw_os_error(rc as i32));
            }
            let count = rows.first().copied().unwrap_or(0) as usize;
            if 4 + count * size_of::<MIB_TCPROW_OWNER_PID>() > len as usize {
                return Err(config::invalid("TCP 连接信息有误"));
            }
            let entries = std::slice::from_raw_parts(
                rows.as_ptr().add(1).cast::<MIB_TCPROW_OWNER_PID>(),
                count,
            );
            return Ok(entries.iter().any(|r| {
                r.dwOwningPid == pid
                    && r.dwLocalAddr.to_ne_bytes() == [127, 0, 0, 1]
                    && r.dwRemoteAddr.to_ne_bytes() == [127, 0, 0, 1]
                    && u16::from_be(r.dwLocalPort as u16) == client.port()
                    && u16::from_be(r.dwRemotePort as u16) == server.port()
            }));
        }
    }
}
pub fn authorize(action: Action) -> io::Result<Authorized> {
    match action {
        Action::Grant => {
            let a = Account::current()?;
            if !a.member() {
                let child = launch(action, &grant_args(&a)?)?;
                unsafe {
                    WaitForSingleObject(child.as_raw_handle(), INFINITE);
                }
                if !a.member() {
                    return Err(config::invalid("Windows 未将当前账户加入性能日志用户组"));
                }
            }
            Ok(Authorized::Grant)
        }
        Action::Helper => {
            let path = binary("presentmon", "PresentMon.exe")?;
            if fs::metadata(&path)?.len() != 980320 {
                return Err(config::invalid("PresentMon 文件与发行版不符"));
            }
            let bytes = fs::read(path)?;
            let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
            listener.set_nonblocking(true)?;
            let nonce =
                unsafe { windows::Win32::System::Com::CoCreateGuid() }.map_err(io::Error::other)?;
            let child = launch(action, &bootstrap(listener.local_addr()?.port(), &nonce))?;
            let pid = unsafe { GetProcessId(child.as_raw_handle()) };
            let start = Instant::now();
            loop {
                if start.elapsed() > Duration::from_secs(25)
                    || unsafe { WaitForSingleObject(child.as_raw_handle(), 0) } == WAIT_OBJECT_0
                {
                    return Err(config::invalid("管理员采集器未能启动"));
                }
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        if !peer_is(&stream, pid)? {
                            continue;
                        }
                        stream.set_nonblocking(false)?;
                        let timeout = Some(Duration::from_secs(20));
                        stream.set_read_timeout(timeout)?;
                        stream.set_write_timeout(timeout)?;
                        let proof = format!("{nonce:?}\n");
                        let mut data = vec![0; proof.len()];
                        stream.read_exact(&mut data)?;
                        if data != proof.as_bytes() {
                            return Err(config::invalid("无法验证管理员采集器"));
                        }
                        stream.write_all(&bytes)?;
                        let mut ready = [0; 6];
                        stream.read_exact(&mut ready)?;
                        if &ready != b"READY\n" {
                            return Err(config::invalid("管理员采集器未就绪"));
                        }
                        stream.set_read_timeout(None)?;
                        stream.set_write_timeout(Some(Duration::from_millis(300)))?;
                        return Ok(Authorized::Helper(stream));
                    }
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(40))
                    }
                    Err(e) => return Err(e),
                }
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn system_identity_and_authenticated_peer() {
        let a = Account::current().unwrap();
        assert!(grant_args(&a).unwrap().ends_with(" /add"));
        assert!(sys_dir().unwrap().join("net.exe").is_file());
        assert!(["pending_relogin", "group", "none"].contains(&permission()));
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let _client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let (s, _) = listener.accept().unwrap();
        assert!(peer_is(&s, std::process::id()).unwrap());
        assert!(!peer_is(&s, 0).unwrap());
        let args = bootstrap(5555, &windows::core::GUID::zeroed());
        assert!(args.len() < 32760);
        assert!(!args.contains("@PORT@"));
    }
    #[test]
    fn worker_verifies_payload_closes_on_invalid_command_and_owner_exit() {
        use std::{
            os::windows::process::CommandExt,
            process::{Command, Stdio},
        };
        // Exercise the real bootstrap without UAC. Substitute only its private
        // staging directory and its administrator-only ACL in this test build.
        let template = include_str!("bootstrap.ps1");
        let first = template.find("    $base =").unwrap();
        let end = template.find("    $env:TEMP =").unwrap();
        let staging="    $scratch = [IO.Path]::Combine([IO.Path]::GetTempPath(),'XingXu-FPS-Test-'+[Guid]::NewGuid().ToString('N'))\n    [void][IO.Directory]::CreateDirectory($scratch)\n";
        let template = format!("{}{}{}", &template[..first], staging, &template[end..]);
        for case in ["invalid_hash", "invalid_command", "disconnect"] {
            let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
            listener.set_nonblocking(true).unwrap();
            let script = template
                .replace("@COLLECTOR@", include_str!("collector.cs"))
                .replace("@PORT@", &listener.local_addr().unwrap().port().to_string())
                .replace("@NONCE@", "test-proof");
            let mut child = Command::new(
                sys_dir()
                    .unwrap()
                    .join("WindowsPowerShell/v1.0/powershell.exe"),
            )
            .args(encoded(&script).split_ascii_whitespace())
            .creation_flags(0x08000000)
            .stderr(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
            let start = Instant::now();
            let mut stream = loop {
                if let Ok((socket, _)) = listener.accept() {
                    break socket;
                }
                assert!(
                    start.elapsed() < Duration::from_secs(20)
                        && child.try_wait().unwrap().is_none(),
                    "bootstrap not connected"
                );
                thread::sleep(Duration::from_millis(30));
            };
            stream.set_nonblocking(false).unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(25)))
                .unwrap();
            assert!(peer_is(&stream, child.id()).unwrap());
            let mut hello = [0; 11];
            stream.read_exact(&mut hello).unwrap();
            assert_eq!(&hello, b"test-proof\n");
            let mut payload = include_bytes!("../../assets/presentmon/PresentMon.exe").to_vec();
            if case == "invalid_hash" {
                payload[0] ^= 1;
            }
            stream.write_all(&payload).unwrap();
            let mut ready = [0u8; 6];
            if case == "invalid_hash" {
                assert!(stream.read_exact(&mut ready).is_err());
            } else {
                let res = stream.read_exact(&mut ready);
                if let Err(e) = res {
                    drop(stream);
                    let p = child.wait_with_output().unwrap();
                    panic!("{case}: {e}: {}", String::from_utf8_lossy(&p.stderr));
                }
                assert_eq!(&ready, b"READY\n");
                if case == "invalid_command" {
                    stream.write_all(&[2]).unwrap();
                }
            }
            drop(stream);
            let limit = Instant::now() + Duration::from_secs(6);
            loop {
                if child.try_wait().unwrap().is_some() {
                    break;
                }
                if Instant::now() > limit {
                    child.kill().unwrap();
                    panic!("worker survived {case}");
                }
                thread::sleep(Duration::from_millis(20));
            }
            let p = child.wait_with_output().unwrap();
            assert_eq!(
                p.status.success(),
                case != "invalid_hash",
                "{case}: {}",
                String::from_utf8_lossy(&p.stderr)
            );
        }
    }
}
