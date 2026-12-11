//! Caixa de areia do `run_code` do modo agente.
//!
//! O código roda num AppContainer do Windows (a mesma jaula dos apps da Microsoft Store):
//! - só enxerga a pasta do projeto (liberada para ele) e as pastas do sistema que todo app lê;
//!   a pasta do usuário (.ssh, Documentos, AppData, navegadores) fica fora de alcance;
//! - não tem internet, a não ser que a pessoa libere naquela vez (capacidade internetClient);
//!   a rede de casa e o próprio PC (localhost) continuam fechados mesmo com internet;
//! - roda dentro de um Job Object: no fim, ou no limite de tempo, ele e todos os filhos morrem,
//!   e há teto de memória e de processos.

use std::ffi::c_void;
use std::fs::File;
use std::os::windows::io::FromRawHandle;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use windows::core::{HRESULT, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, LocalFree, SetHandleInformation, ERROR_ALREADY_EXISTS, HANDLE, HANDLE_FLAGS, HANDLE_FLAG_INHERIT, HLOCAL, WAIT_OBJECT_0};
use windows::Win32::Security::Authorization::{ConvertSidToStringSidW, ConvertStringSidToSidW};
use windows::Win32::Security::Isolation::{CreateAppContainerProfile, DeriveAppContainerSidFromAppContainerName, GetAppContainerFolderPath};
use windows::Win32::Security::{FreeSid, PSID, SECURITY_ATTRIBUTES, SECURITY_CAPABILITIES, SID_AND_ATTRIBUTES};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::JobObjects::*;
use windows::Win32::System::Pipes::CreatePipe;
use windows::Win32::System::Threading::*;

const NAME: &str = "PrunkiE.Agente";
/// Capacidade "internetClient": saída para a internet, sem rede local.
const INTERNET: &str = "S-1-15-3-1";
const SE_GROUP_ENABLED: u32 = 4;

pub struct Output {
    pub stdout: File,
    pub stderr: File,
    pub job: Job,
}

/// Processo rodando na jaula. `wait` espera até o limite e mata tudo no fim.
pub struct Job {
    job: HANDLE,
    process: HANDLE,
}

impl Job {
    /// Espera o processo terminar (ou o limite) e devolve (código de saída, passou do tempo).
    pub fn wait(&self, limit: Duration) -> (Option<i32>, bool) {
        let start = Instant::now();
        loop {
            if unsafe { WaitForSingleObject(self.process, 100) } == WAIT_OBJECT_0 {
                let mut code = 0u32;
                let ok = unsafe { GetExitCodeProcess(self.process, &mut code) }.is_ok();
                // Filhos que ficaram para trás também morrem: nada continua rodando escondido.
                unsafe { let _ = TerminateJobObject(self.job, 1); }
                return (ok.then_some(code as i32), false);
            }
            if start.elapsed() > limit {
                unsafe { let _ = TerminateJobObject(self.job, 1); }
                return (None, true);
            }
        }
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        unsafe {
            let _ = TerminateJobObject(self.job, 1);
            let _ = CloseHandle(self.process);
            let _ = CloseHandle(self.job);
        }
    }
}

pub struct Sandbox {
    sid: PSID,
    sid_str: String,
    /// Pasta própria da jaula (%LOCALAPPDATA%\Packages\PrunkiE.Agente\AC): ela pode gravar aqui.
    pub folder: PathBuf,
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        unsafe { FreeSid(self.sid) };
    }
}

fn e(what: &str, err: impl std::fmt::Display) -> String {
    format!("{what}: {err}")
}

impl Sandbox {
    pub fn open() -> Result<Sandbox, String> {
        unsafe {
            let name = HSTRING::from(NAME);
            let sid = match CreateAppContainerProfile(&name, &HSTRING::from("PrunkiE - agente"), &HSTRING::from("Código do modo agente do PrunkiE, isolado do resto do PC"), None) {
                Ok(s) => s,
                Err(x) if x.code() == HRESULT::from_win32(ERROR_ALREADY_EXISTS.0) => DeriveAppContainerSidFromAppContainerName(&name).map_err(|x| e("não consegui achar a área isolada", x))?,
                Err(x) => return Err(e("não consegui criar a área isolada", x)),
            };
            let mut s = PWSTR::null();
            if let Err(x) = ConvertSidToStringSidW(sid, &mut s) {
                FreeSid(sid);
                return Err(e("SID da área isolada", x));
            }
            let sid_str = s.to_string().unwrap_or_default();
            LocalFree(Some(HLOCAL(s.0 as *mut c_void)));
            let folder = match GetAppContainerFolderPath(&HSTRING::from(sid_str.as_str())) {
                Ok(p) => {
                    let f = PathBuf::from(p.to_string().unwrap_or_default());
                    CoTaskMemFree(Some(p.0 as *const c_void));
                    f
                }
                Err(x) => {
                    FreeSid(sid);
                    return Err(e("pasta da área isolada", x));
                }
            };
            if !folder.is_dir() {
                FreeSid(sid);
                return Err(format!("a pasta da área isolada não existe: {}", folder.display()));
            }
            Ok(Sandbox { sid, sid_str, folder })
        }
    }

    /// Libera uma pasta para a jaula: "M" (ler e gravar, sem mexer nas permissões) ou "RX" (só ler e rodar).
    /// Fica anotado na pasta da jaula para não repetir (repetir faria o Windows reaplicar a permissão em tudo).
    pub fn grant(&self, dir: &Path, rights: &str) -> Result<(), String> {
        let log = self.folder.join("pastas-liberadas.txt");
        let line = format!("{rights} {}", dir.display());
        let done = std::fs::read_to_string(&log).unwrap_or_default();
        if done.lines().any(|l| l == line) && dir.is_dir() {
            return Ok(());
        }
        let mut c = std::process::Command::new("icacls");
        {
            use std::os::windows::process::CommandExt;
            c.creation_flags(0x0800_0000);
        }
        let out = c.arg(dir).arg("/grant").arg(format!("*{}:(OI)(CI){rights}", self.sid_str)).arg("/Q").output().map_err(|x| e("icacls", x))?;
        if !out.status.success() {
            return Err(format!("não consegui liberar {} para a área isolada: {}", dir.display(), String::from_utf8_lossy(&out.stdout).trim()));
        }
        let _ = std::fs::write(&log, format!("{done}{line}\n"));
        Ok(())
    }

    /// Roda `exe` com `args` na jaula, com `cwd` como pasta de trabalho.
    pub fn spawn(&self, exe: &Path, args: &[String], cwd: &Path, env: &[(String, String)], internet: bool) -> Result<Output, String> {
        unsafe {
            let sa = SECURITY_ATTRIBUTES { nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: std::ptr::null_mut(), bInheritHandle: true.into() };
            let (mut in_r, mut in_w, mut out_r, mut out_w, mut err_r, mut err_w) = (HANDLE::default(), HANDLE::default(), HANDLE::default(), HANDLE::default(), HANDLE::default(), HANDLE::default());
            CreatePipe(&mut in_r, &mut in_w, Some(&sa), 0).map_err(|x| e("pipe", x))?;
            CreatePipe(&mut out_r, &mut out_w, Some(&sa), 0).map_err(|x| e("pipe", x))?;
            CreatePipe(&mut err_r, &mut err_w, Some(&sa), 0).map_err(|x| e("pipe", x))?;
            for h in [in_w, out_r, err_r] {
                let _ = SetHandleInformation(h, HANDLE_FLAG_INHERIT.0, HANDLE_FLAGS(0));
            }
            // Sem entrada: o código lê fim de arquivo.
            let _ = CloseHandle(in_w);
            let close_child_ends = || {
                let _ = CloseHandle(in_r);
                let _ = CloseHandle(out_w);
                let _ = CloseHandle(err_w);
            };

            let mut internet_sid = PSID::default();
            let mut caps: Vec<SID_AND_ATTRIBUTES> = Vec::new();
            if internet {
                ConvertStringSidToSidW(&HSTRING::from(INTERNET), &mut internet_sid).map_err(|x| e("capacidade de internet", x))?;
                caps.push(SID_AND_ATTRIBUTES { Sid: internet_sid, Attributes: SE_GROUP_ENABLED });
            }
            let sc = SECURITY_CAPABILITIES {
                AppContainerSid: self.sid,
                Capabilities: if caps.is_empty() { std::ptr::null_mut() } else { caps.as_mut_ptr() },
                CapabilityCount: caps.len() as u32,
                Reserved: 0,
            };

            let mut size = 0usize;
            let _ = InitializeProcThreadAttributeList(None, 2, None, &mut size);
            let mut buf = vec![0u8; size];
            let list = LPPROC_THREAD_ATTRIBUTE_LIST(buf.as_mut_ptr() as *mut c_void);
            InitializeProcThreadAttributeList(Some(list), 2, None, &mut size).map_err(|x| e("atributos", x))?;
            // Só estes três canais passam para o processo: nenhuma outra alça do app vaza para ele.
            let handles = [in_r, out_w, err_w];
            let r = UpdateProcThreadAttribute(list, 0, PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES as usize, Some(&sc as *const _ as *const c_void), std::mem::size_of::<SECURITY_CAPABILITIES>(), None, None)
                .and_then(|_| UpdateProcThreadAttribute(list, 0, PROC_THREAD_ATTRIBUTE_HANDLE_LIST as usize, Some(handles.as_ptr() as *const c_void), std::mem::size_of_val(&handles), None, None));
            if let Err(x) = r {
                DeleteProcThreadAttributeList(list);
                close_child_ends();
                return Err(e("atributos", x));
            }

            let mut si = STARTUPINFOEXW::default();
            si.StartupInfo.cb = std::mem::size_of::<STARTUPINFOEXW>() as u32;
            si.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
            si.StartupInfo.hStdInput = in_r;
            si.StartupInfo.hStdOutput = out_w;
            si.StartupInfo.hStdError = err_w;
            si.lpAttributeList = list;

            let mut cmd: Vec<u16> = std::iter::once(quote(&exe.to_string_lossy())).chain(args.iter().map(|a| quote(a))).collect::<Vec<_>>().join(" ").encode_utf16().chain([0]).collect();
            let mut vars: Vec<&(String, String)> = env.iter().collect();
            vars.sort_by_key(|(k, _)| k.to_ascii_uppercase());
            let block: Vec<u16> = vars.iter().flat_map(|(k, v)| format!("{k}={v}").encode_utf16().chain([0]).collect::<Vec<_>>()).chain([0, 0]).collect();
            let mut pi = PROCESS_INFORMATION::default();
            let created = CreateProcessW(
                &HSTRING::from(exe.as_os_str()),
                Some(PWSTR(cmd.as_mut_ptr())),
                None,
                None,
                true,
                EXTENDED_STARTUPINFO_PRESENT | CREATE_SUSPENDED | CREATE_NO_WINDOW | CREATE_UNICODE_ENVIRONMENT,
                Some(block.as_ptr() as *const c_void),
                &HSTRING::from(cwd.as_os_str()),
                &si.StartupInfo,
                &mut pi,
            );
            DeleteProcThreadAttributeList(list);
            close_child_ends();
            if !internet_sid.is_invalid() {
                LocalFree(Some(HLOCAL(internet_sid.0)));
            }
            let (stdout, stderr) = (File::from_raw_handle(out_r.0), File::from_raw_handle(err_r.0));
            created.map_err(|x| e("não consegui iniciar o código na área isolada", x))?;

            let kill = |pi: &PROCESS_INFORMATION| {
                let _ = TerminateProcess(pi.hProcess, 1);
                let _ = CloseHandle(pi.hThread);
                let _ = CloseHandle(pi.hProcess);
            };
            let job = match CreateJobObjectW(None, PCWSTR::null()) {
                Ok(j) => j,
                Err(x) => {
                    kill(&pi);
                    return Err(e("Job Object", x));
                }
            };
            let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_PROCESS_MEMORY | JOB_OBJECT_LIMIT_ACTIVE_PROCESS | JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION;
            info.BasicLimitInformation.ActiveProcessLimit = 32;
            info.ProcessMemoryLimit = 4 << 30;
            let set = SetInformationJobObject(job, JobObjectExtendedLimitInformation, &info as *const _ as *const c_void, std::mem::size_of_val(&info) as u32)
                .and_then(|_| AssignProcessToJobObject(job, pi.hProcess));
            if let Err(x) = set {
                kill(&pi);
                let _ = CloseHandle(job);
                return Err(e("Job Object", x));
            }
            ResumeThread(pi.hThread);
            let _ = CloseHandle(pi.hThread);
            Ok(Output { stdout, stderr, job: Job { job, process: pi.hProcess } })
        }
    }
}

/// Aspas no padrão das linhas de comando do Windows.
fn quote(a: &str) -> String {
    if !a.is_empty() && !a.contains([' ', '\t', '"', '\n']) {
        return a.to_string();
    }
    let mut out = String::from("\"");
    let mut slashes = 0;
    for c in a.chars() {
        match c {
            '\\' => slashes += 1,
            '"' => {
                out.push_str(&"\\".repeat(slashes * 2 + 1));
                out.push('"');
                slashes = 0;
            }
            _ => {
                out.push_str(&"\\".repeat(slashes));
                out.push(c);
                slashes = 0;
            }
        }
    }
    out.push_str(&"\\".repeat(slashes * 2));
    out.push('"');
    out
}

#[cfg(test)]
#[test]
fn quoting() {
    assert_eq!(quote("abc"), "abc");
    assert_eq!(quote("C:\\a b\\x.py"), "\"C:\\a b\\x.py\"");
    assert_eq!(quote("a\"b"), "\"a\\\"b\"");
    assert_eq!(quote("C:\\dir\\"), "C:\\dir\\");
    assert_eq!(quote("C:\\my dir\\"), "\"C:\\my dir\\\\\"");
}
