use super::*;

pub const PUBLISHER_BLOCKED_WINE_PROTON_CODE: &str = "publisher_blocked_wine_proton";
pub const PUBLISHER_BLOCKED_WINE_PROTON_MESSAGE: &str = "The publisher of this game does not allow it to run on Windows compatibility software (error code E111000B).";

pub fn is_publisher_wine_proton_block_log_line(line: &str) -> bool {
    let lower = line.to_ascii_lowercase();
    lower.contains("e111000b")
        || lower.contains("wine, proton, and steam deck are not supported by this application")
        || lower.contains("wine, proton and steam deck are not supported")
        || lower.contains(PUBLISHER_BLOCKED_WINE_PROTON_CODE)
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct ObservedWineProcess {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pid: Option<String>,
    pub tid: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image_name: Option<String>,
    pub first_line: usize,
    pub line_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct WineExceptionRecord {
    pub line_number: usize,
    pub exception_code: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exception_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fault_address: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub module_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub module_base: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rva: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thread_id: Option<String>,
    pub context_registers: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub info_0: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub info_1: Option<String>,
    pub source: String,
    pub raw_line: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct LogLineSample {
    pub line_number: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thread_id: Option<String>,
    pub kind: String,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct ThreadContextActivity {
    pub set_thread_context: usize,
    pub get_thread_context: usize,
    pub suspend_thread: usize,
    pub resume_thread: usize,
    pub debug_register_lines: usize,
    /// True when any Dr0–Dr3 / Dr7 value observed in the log is non-zero, i.e. hardware
    /// breakpoints were actually armed rather than merely dumped.
    pub debug_registers_armed: bool,
    pub samples: Vec<LogLineSample>,
    pub debug_register_samples: Vec<LogLineSample>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WineSigsysTraceEntry {
    pub line_number: usize,
    pub rax: String,
    pub rax_ordinal: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub syscall_name: Option<String>,
    pub rip: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AccessViolationRegisterDump {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub addr: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub info_0: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub info_1: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rip: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rsp: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rbp: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rax: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rbx: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rcx: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rdx: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rsi: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rdi: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub r8: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub r9: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub r10: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub r11: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub r12: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub r13: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub r14: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub r15: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub eflags: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AccessViolationRecord {
    pub line_number: usize,
    #[serde(flatten)]
    pub registers: AccessViolationRegisterDump,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PrecedingSyscallTrail {
    pub before_first_access_violation: Vec<WineSigsysTraceEntry>,
    pub before_last_access_violation: Vec<WineSigsysTraceEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PrecedingSyscallTraceTrail {
    pub before_first_access_violation: Vec<String>,
    pub before_last_access_violation: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct MissingImportOrDll {
    pub line_number: usize,
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dll: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub function: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub needed_by: Option<String>,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct ServiceOrDriverEvent {
    pub line_number: usize,
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub service_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub driver: Option<String>,
    pub failed: bool,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct CompatibilityLaunchDiagnosis {
    pub instance_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub analyzed_log_path: Option<String>,
    pub total_lines_scanned: usize,
    /// 1-based line number in the log file of the first analysed line (the analyser keeps the
    /// tail of logs longer than `max_lines`, because crashes are at the end).
    pub first_line_number: usize,
    pub truncated: bool,
    pub processes: Vec<ObservedWineProcess>,
    pub exceptions: Vec<WineExceptionRecord>,
    pub exception_code_counts: BTreeMap<String, usize>,
    pub thread_context_activity: ThreadContextActivity,
    pub missing_imports_or_dlls: Vec<MissingImportOrDll>,
    pub service_or_driver_events: Vec<ServiceOrDriverEvent>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub single_step_count: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub veh_pass_count: Option<usize>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub access_violation_records: Vec<AccessViolationRecord>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preceding_syscalls: Option<PrecedingSyscallTrail>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preceding_syscall_traces: Option<PrecedingSyscallTraceTrail>,
}

/// Split Wine's `+pid`/`+tid`/`+timestamp` debug prefix (`0020:0024:trace:...`, `0024: init_thread(`)
/// off a log line, returning `(pid, tid, rest)`.
pub(super) fn split_wine_debug_prefix(line: &str) -> (Option<String>, Option<String>, &str) {
    let trimmed = line.trim_start();
    let mut rest = trimmed;
    let mut ids: Vec<&str> = Vec::new();
    while let Some(idx) = rest.find(':') {
        let seg = &rest[..idx];
        if ids.len() < 2
            && (4..=8).contains(&seg.len())
            && seg.bytes().all(|b| b.is_ascii_hexdigit())
        {
            ids.push(seg);
            rest = &rest[idx + 1..];
            continue;
        }
        if ids.is_empty()
            && seg.len() <= 20
            && seg.contains('.')
            && seg.bytes().all(|b| b.is_ascii_digit() || b == b'.')
        {
            rest = &rest[idx + 1..];
            continue;
        }
        break;
    }
    match ids.len() {
        2 => (
            Some(ids[0].to_ascii_lowercase()),
            Some(ids[1].to_ascii_lowercase()),
            rest,
        ),
        1 => (None, Some(ids[0].to_ascii_lowercase()), rest),
        _ => (None, None, trimmed),
    }
}

pub(super) fn parse_hex_u64(raw: &str) -> Option<u64> {
    let t = raw
        .trim()
        .trim_matches(|c: char| matches!(c, ',' | ')' | '(' | ';' | ':' | '.' | ']' | '['));
    let t = t
        .strip_prefix("0x")
        .or_else(|| t.strip_prefix("0X"))
        .unwrap_or(t);
    if t.is_empty() || t.len() > 16 || !t.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    u64::from_str_radix(t, 16).ok()
}

/// Value of a `key=value` token in `text` (key matched case-insensitively at a word boundary).
pub(super) fn extract_kv_token<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    let lower = text.to_ascii_lowercase();
    let needle = format!("{}=", key.to_ascii_lowercase());
    let mut search_from = 0;
    while let Some(rel) = lower[search_from..].find(&needle) {
        let idx = search_from + rel;
        let boundary_ok = idx == 0
            || !lower.as_bytes()[idx - 1].is_ascii_alphanumeric()
                && lower.as_bytes()[idx - 1] != b'_';
        if boundary_ok {
            let start = idx + needle.len();
            let end = text[start..]
                .find(|c: char| c.is_whitespace() || matches!(c, ',' | ')' | '}' | ';'))
                .map(|e| start + e)
                .unwrap_or(text.len());
            let val = &text[start..end];
            if !val.is_empty() {
                return Some(val);
            }
        }
        search_from = idx + needle.len();
    }
    None
}

/// Wine `trace:seh:sigsys_handler` uses `SIGSYS, rax 0x..., rip 0x...` (space, not `=`).
pub(super) fn extract_wine_debug_scalar<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    extract_kv_token(text, key).or_else(|| {
        let lower = text.to_ascii_lowercase();
        let needle = format!("{} ", key.to_ascii_lowercase());
        let mut search_from = 0;
        while let Some(rel) = lower[search_from..].find(&needle) {
            let idx = search_from + rel;
            let boundary_ok = idx == 0
                || !lower.as_bytes()[idx - 1].is_ascii_alphanumeric()
                    && lower.as_bytes()[idx - 1] != b'_';
            if boundary_ok {
                let start = idx + needle.len();
                let end = text[start..]
                    .find(|c: char| c.is_whitespace() || matches!(c, ',' | ')' | '}' | ';' | '.'))
                    .map(|e| start + e)
                    .unwrap_or(text.len());
                let val = text[start..end].trim();
                if !val.is_empty() {
                    return Some(val);
                }
            }
            search_from = idx + needle.len();
        }
        None
    })
}

pub(super) fn normalize_exception_code(raw: &str) -> Option<String> {
    let value = parse_hex_u64(raw)?;
    if value > u32::MAX as u64 {
        return None;
    }
    Some(format!("{value:08x}"))
}

/// `status c0000005` / `status 0xc0000142` tokens on Wine loader/module lines.
pub(super) fn extract_wine_loader_status_code(lower: &str) -> Option<String> {
    let mut search = lower;
    while let Some(idx) = search.find("status ") {
        let rest = search[idx + "status ".len()..].trim_start();
        let tok = rest
            .split(|c: char| c.is_whitespace() || matches!(c, ',' | ';' | ')'))
            .next()
            .unwrap_or("");
        let tok = tok.trim_start_matches("0x");
        if let Some(code) = normalize_exception_code(tok) {
            return Some(code);
        }
        search = rest;
    }
    None
}

pub(super) fn exception_code_name(code: &str) -> Option<&'static str> {
    Some(match code {
        "c0000005" => "EXCEPTION_ACCESS_VIOLATION",
        "80000001" => "EXCEPTION_GUARD_PAGE",
        "80000002" => "EXCEPTION_DATATYPE_MISALIGNMENT",
        "80000003" => "EXCEPTION_BREAKPOINT",
        "80000004" => "EXCEPTION_SINGLE_STEP",
        "c000001d" => "EXCEPTION_ILLEGAL_INSTRUCTION",
        "c0000096" => "EXCEPTION_PRIV_INSTRUCTION",
        "c0000094" => "EXCEPTION_INT_DIVIDE_BY_ZERO",
        "c00000fd" => "EXCEPTION_STACK_OVERFLOW",
        "c0000409" => "STATUS_STACK_BUFFER_OVERRUN",
        "c00000ff" => "STATUS_BAD_FUNCTION_TABLE",
        "c0000135" => "STATUS_DLL_NOT_FOUND",
        "c0000139" => "STATUS_ENTRYPOINT_NOT_FOUND",
        "c0000142" => "STATUS_DLL_INIT_FAILED",
        "e06d7363" => "MSVC_CPP_EXCEPTION",
        "406d1388" => "MS_VC_SET_THREAD_NAME",
        "40010006" => "DBG_PRINTEXCEPTION_C",
        "4001000a" => "DBG_PRINTEXCEPTION_WIDE_C",
        c if c.starts_with("bad00") => "CUSTOM_GUARD_EXCEPTION_0xBAD00XXX",
        _ => return None,
    })
}

/// Wine 11 x86_64 ntdll syscall ordinal (low 12 bits of `eax` / `rax`).
pub fn wine_nt_syscall_name(ordinal: u32) -> Option<&'static str> {
    Some(match ordinal & 0xfff {
        0x008 => "NtWriteFile",
        0x00d => "NtSetInformationThread",
        0x00f => "NtClose",
        0x019 => "NtQueryInformationProcess",
        0x023 => "NtQueryVirtualMemory",
        0x025 => "NtQueryInformationThread",
        0x026 => "NtOpenProcess",
        0x027 => "NtSetInformationFile",
        0x036 => "NtQuerySystemInformation",
        0x050 => "NtProtectVirtualMemory",
        0x055 => "NtCreateFile",
        0x0b5 => "NtOpenProcessToken",
        0x0c6 => "NtQuerySecurityObject",
        0x0e6 => "NtSetInformationToken",
        0x0ec => "NtSetSecurityObject",
        _ => return None,
    })
}

pub(super) fn format_hex_u64(v: u64) -> String {
    format!("0x{v:016x}")
}

pub(super) fn parse_exception_info_index(text: &str) -> Option<(usize, u64)> {
    let lower = text.to_ascii_lowercase();
    let i = lower.find("info[")?;
    let after_bracket = &text[i + 5..];
    let end_bracket = after_bracket.find(']')?;
    let idx: usize = after_bracket[..end_bracket].parse().ok()?;
    let val_text = after_bracket[end_bracket + 1..].trim_start_matches(['=', ':', ' ']);
    let val_end = val_text
        .find(|c: char| c.is_whitespace())
        .unwrap_or(val_text.len());
    let val = parse_hex_u64(&val_text[..val_end])?;
    Some((idx, val))
}

pub(super) fn parse_sigsys_trace_line(line_no: usize, rest: &str) -> Option<WineSigsysTraceEntry> {
    let lower = rest.to_ascii_lowercase();
    if !lower.contains("sigsys") {
        return None;
    }
    let rax = extract_wine_debug_scalar(rest, "rax").and_then(parse_hex_u64)?;
    let rip = extract_wine_debug_scalar(rest, "rip").and_then(parse_hex_u64)?;
    let ordinal = (rax & 0xfff) as u32;
    Some(WineSigsysTraceEntry {
        line_number: line_no,
        rax: format_hex_u64(rax),
        rax_ordinal: format!("{ordinal:03x}"),
        syscall_name: wine_nt_syscall_name(ordinal).map(str::to_string),
        rip: format_hex_u64(rip),
    })
}

pub(super) fn veh_handler_returned_continue_execution(lower: &str) -> bool {
    if !lower.contains("handler at") || !lower.contains("returned") {
        return false;
    }
    let after = lower.split("returned").nth(1).unwrap_or("").trim();
    let tok = after.split_whitespace().next().unwrap_or("");
    matches!(tok, "ffffffff" | "0xffffffff" | "-1" | "0x-1")
        || parse_hex_u64(tok).is_some_and(|v| v as u32 == 0xffff_ffff)
}

pub(super) fn reg_from_map(regs: &BTreeMap<String, String>, key: &str) -> Option<String> {
    regs.get(key).cloned()
}

pub(super) fn access_violation_dump_from_exception(
    ex: &WineExceptionRecord,
) -> AccessViolationRegisterDump {
    let r = &ex.context_registers;
    AccessViolationRegisterDump {
        addr: ex.fault_address.clone(),
        info_0: ex.info_0.clone(),
        info_1: ex.info_1.clone(),
        rip: reg_from_map(r, "rip"),
        rsp: reg_from_map(r, "rsp"),
        rbp: reg_from_map(r, "rbp"),
        rax: reg_from_map(r, "rax"),
        rbx: reg_from_map(r, "rbx"),
        rcx: reg_from_map(r, "rcx"),
        rdx: reg_from_map(r, "rdx"),
        rsi: reg_from_map(r, "rsi"),
        rdi: reg_from_map(r, "rdi"),
        r8: reg_from_map(r, "r8"),
        r9: reg_from_map(r, "r9"),
        r10: reg_from_map(r, "r10"),
        r11: reg_from_map(r, "r11"),
        r12: reg_from_map(r, "r12"),
        r13: reg_from_map(r, "r13"),
        r14: reg_from_map(r, "r14"),
        r15: reg_from_map(r, "r15"),
        eflags: reg_from_map(r, "eflags"),
    }
}

pub(super) const PRECEDING_SIGSYS_LIMIT: usize = 12;
pub(super) const PRECEDING_SYSCALL_TRACE_LIMIT: usize = 16;

pub(super) fn is_wine_syscall_trace_line(lower: &str) -> bool {
    if !lower.contains("trace:syscall:") {
        return false;
    }
    lower.contains("syscall") || lower.contains("sysret")
}

pub(super) fn preceding_syscall_traces_before(
    access_line: usize,
    traces: &[(usize, String)],
    limit: usize,
) -> Vec<String> {
    traces
        .iter()
        .filter(|(line_no, _)| *line_no < access_line)
        .rev()
        .take(limit)
        .map(|(_, text)| text.clone())
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect()
}

pub(super) fn finalize_preceding_syscall_traces(
    diagnosis: &mut CompatibilityLaunchDiagnosis,
    syscall_traces: &[(usize, String)],
) {
    if syscall_traces.is_empty() {
        return;
    }
    let av_lines: Vec<usize> = diagnosis
        .exceptions
        .iter()
        .filter(|e| e.exception_code == "c0000005")
        .map(|e| e.line_number)
        .collect();
    if av_lines.is_empty() {
        return;
    }
    let first_line = av_lines.first().copied();
    let last_line = av_lines.last().copied();
    diagnosis.preceding_syscall_traces = Some(PrecedingSyscallTraceTrail {
        before_first_access_violation: first_line
            .map(|l| {
                preceding_syscall_traces_before(l, syscall_traces, PRECEDING_SYSCALL_TRACE_LIMIT)
            })
            .unwrap_or_default(),
        before_last_access_violation: last_line
            .map(|l| {
                preceding_syscall_traces_before(l, syscall_traces, PRECEDING_SYSCALL_TRACE_LIMIT)
            })
            .unwrap_or_default(),
    });
}

pub(super) fn preceding_syscalls_before(
    access_line: usize,
    sigsys: &[WineSigsysTraceEntry],
) -> Vec<WineSigsysTraceEntry> {
    sigsys
        .iter()
        .filter(|e| e.line_number < access_line)
        .rev()
        .take(PRECEDING_SIGSYS_LIMIT)
        .cloned()
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect()
}

pub(super) fn finalize_seh_sigsys_analysis(
    diagnosis: &mut CompatibilityLaunchDiagnosis,
    sigsys_entries: &[WineSigsysTraceEntry],
) {
    let av_indices: Vec<usize> = diagnosis
        .exceptions
        .iter()
        .enumerate()
        .filter(|(_, e)| e.exception_code == "c0000005")
        .map(|(i, _)| i)
        .collect();
    diagnosis.access_violation_records = av_indices
        .iter()
        .rev()
        .take(5)
        .rev()
        .map(|&idx| {
            let ex = &diagnosis.exceptions[idx];
            AccessViolationRecord {
                line_number: ex.line_number,
                registers: access_violation_dump_from_exception(ex),
            }
        })
        .collect();

    let first_line = av_indices
        .first()
        .map(|&i| diagnosis.exceptions[i].line_number);
    let last_line = av_indices
        .last()
        .map(|&i| diagnosis.exceptions[i].line_number);
    if first_line.is_some() || last_line.is_some() {
        diagnosis.preceding_syscalls = Some(PrecedingSyscallTrail {
            before_first_access_violation: first_line
                .map(|l| preceding_syscalls_before(l, sigsys_entries))
                .unwrap_or_default(),
            before_last_access_violation: last_line
                .map(|l| preceding_syscalls_before(l, sigsys_entries))
                .unwrap_or_default(),
        });
    }
}

pub(super) fn register_key_for_token(name: &str) -> Option<String> {
    let lower = name.trim().to_ascii_lowercase();
    let canonical = match lower.as_str() {
        "rip" | "rsp" | "rbp" | "rdi" | "rsi" | "rax" | "rbx" | "rcx" | "rdx" | "r8" | "r9"
        | "r10" | "r11" | "r12" | "r13" | "r14" | "r15" | "dr0" | "dr1" | "dr2" | "dr3" | "dr6"
        | "dr7" | "eflags" | "mxcsr" => lower,
        "cs" | "ss" | "ds" | "es" | "fs" | "gs" => format!("seg_{lower}"),
        "flags" => "eflags".to_string(),
        _ => return None,
    };
    Some(canonical)
}

/// Parse register tokens from both Wine `+seh` dumps (`rip=...`) and winedbg dumps (`rip:...`).
pub(super) fn parse_register_tokens(text: &str, allow_flags: bool) -> BTreeMap<String, String> {
    let mut regs = BTreeMap::new();
    for token in text.split(|c: char| c.is_whitespace() || matches!(c, ',' | '{' | '}')) {
        let Some(sep) = token.find(['=', ':']) else {
            continue;
        };
        let (name, value) = (&token[..sep], &token[sep + 1..]);
        if !allow_flags && name.eq_ignore_ascii_case("flags") {
            continue;
        }
        let Some(key) = register_key_for_token(name) else {
            continue;
        };
        if let Some(v) = parse_hex_u64(value) {
            regs.insert(key, format!("0x{v:016x}"));
        }
    }
    regs
}

pub(super) fn line_mentions_debug_registers(lower: &str) -> bool {
    (0..=7).any(|i| {
        lower.contains(&format!("dr{i}="))
            || lower.contains(&format!("dr{i}:"))
            || lower.contains(&format!("dr{i} ="))
    })
}

pub(super) fn debug_registers_armed(regs: &BTreeMap<String, String>) -> bool {
    ["dr0", "dr1", "dr2", "dr3", "dr7"].iter().any(|k| {
        regs.get(*k)
            .and_then(|v| parse_hex_u64(v))
            .is_some_and(|v| v != 0)
    })
}

/// First `L"..."` or `"..."` quoted string in `text`, with Wine's doubled backslashes collapsed.
pub(super) fn first_quoted_string(text: &str) -> Option<String> {
    let start = text.find('"')?;
    let rest = &text[start + 1..];
    let end = rest.find('"')?;
    let val = rest[..end].replace("\\\\", "\\");
    if val.trim().is_empty() {
        None
    } else {
        Some(val)
    }
}

pub(super) fn windows_basename(path: &str) -> String {
    path.trim()
        .trim_matches('"')
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or("")
        .to_string()
}

/// First whitespace-delimited token whose basename ends with one of `exts` (e.g. `.sys`).
pub(super) fn find_token_with_extension(text: &str, exts: &[&str]) -> Option<String> {
    for raw in text.split(|c: char| c.is_whitespace() || matches!(c, ',' | '(' | ')' | '\'')) {
        let token =
            raw.trim_matches(|c: char| matches!(c, '"' | '`' | ':' | ';' | '.' | ']' | '['));
        let token = token.strip_prefix("L\"").unwrap_or(token).trim_matches('"');
        let base = windows_basename(token);
        let lower = base.to_ascii_lowercase();
        if exts
            .iter()
            .any(|ext| lower.ends_with(ext) && lower.len() > ext.len())
        {
            return Some(base);
        }
    }
    None
}

/// Infer the exception code for winedbg's `Unhandled exception: <description>` form.
pub(super) fn exception_code_from_description(lower: &str) -> Option<&'static str> {
    if lower.contains("page fault") || lower.contains("access violation") {
        Some("c0000005")
    } else if lower.contains("privileged instruction") {
        Some("c0000096")
    } else if lower.contains("illegal instruction") {
        Some("c000001d")
    } else if lower.contains("single step") {
        Some("80000004")
    } else if lower.contains("breakpoint") {
        Some("80000003")
    } else if lower.contains("stack overflow") {
        Some("c00000fd")
    } else if lower.contains("divide by zero") {
        Some("c0000094")
    } else {
        None
    }
}

pub(super) fn hex_after_phrase(text: &str, lower: &str, phrase: &str) -> Option<u64> {
    let idx = lower.find(phrase)?;
    let rest = &text[idx + phrase.len()..];
    rest.split_whitespace().next().and_then(parse_hex_u64)
}

/// Thread id in `(thread 0024)` / `in thread 24` forms.
pub(super) fn thread_id_from_text(lower: &str) -> Option<String> {
    for phrase in ["(thread ", "in thread "] {
        if let Some(idx) = lower.find(phrase) {
            let rest = &lower[idx + phrase.len()..];
            let tok: String = rest.chars().take_while(|c| c.is_ascii_hexdigit()).collect();
            if !tok.is_empty() {
                return Some(format!("{:0>4}", tok));
            }
        }
    }
    None
}

#[derive(Default)]
pub(super) struct LaunchLogAnalyzer {
    diagnosis: CompatibilityLaunchDiagnosis,
    tid_order: Vec<String>,
    tid_info: BTreeMap<String, ObservedWineProcess>,
    pid_image: BTreeMap<String, String>,
    loaded_modules: Vec<(String, u64)>,
    last_exception_by_tid: BTreeMap<String, (usize, usize)>,
    last_exception: Option<(usize, usize)>,
    missing_seen: HashSet<(String, Option<String>, Option<String>)>,
    saw_seh_trace: bool,
    single_step_count: usize,
    veh_pass_count: usize,
    last_single_step_line: Option<usize>,
    sigsys_entries: Vec<WineSigsysTraceEntry>,
    syscall_trace_lines: Vec<(usize, String)>,
    pending_info_exception: Option<usize>,
}

impl LaunchLogAnalyzer {
    fn note_thread(&mut self, line_no: usize, pid: Option<&str>, tid: &str) {
        if !self.tid_info.contains_key(tid) {
            if self.tid_order.len() >= 256 {
                return;
            }
            self.tid_order.push(tid.to_string());
            self.tid_info.insert(
                tid.to_string(),
                ObservedWineProcess {
                    pid: None,
                    tid: tid.to_string(),
                    image_name: None,
                    first_line: line_no,
                    line_count: 0,
                },
            );
        }
        if let Some(info) = self.tid_info.get_mut(tid) {
            info.line_count += 1;
            if info.pid.is_none() {
                info.pid = pid.map(str::to_string);
            }
        }
    }

    fn resolve_module(&self, addr: u64) -> Option<(String, u64)> {
        self.loaded_modules
            .iter()
            .filter(|(_, base)| *base <= addr && addr - *base < 0x1000_0000)
            .max_by_key(|(_, base)| *base)
            .cloned()
    }

    fn push_exception(
        &mut self,
        line_no: usize,
        tid: Option<String>,
        code: String,
        addr: Option<u64>,
        source: &str,
        raw: &str,
    ) {
        *self
            .diagnosis
            .exception_code_counts
            .entry(code.clone())
            .or_insert(0) += 1;
        if self.diagnosis.exceptions.len() >= MAX_DIAGNOSIS_ENTRIES {
            return;
        }
        let is_single_step = code == "80000004";
        let is_av_dispatch = code == "c0000005" && source == "seh_dispatch";
        let mut record = WineExceptionRecord {
            line_number: line_no,
            exception_name: exception_code_name(&code).map(str::to_string),
            exception_code: code,
            fault_address: addr.map(|a| format!("0x{a:016x}")),
            thread_id: tid.clone(),
            source: source.to_string(),
            raw_line: truncate_for_report(raw, 400),
            ..Default::default()
        };
        if let Some(a) = addr {
            if let Some((name, base)) = self.resolve_module(a) {
                record.module_name = Some(name);
                record.module_base = Some(format!("0x{base:016x}"));
                record.rva = Some(format!("0x{:x}", a - base));
            }
            record
                .context_registers
                .insert("rip".to_string(), format!("0x{a:016x}"));
        }
        let idx = self.diagnosis.exceptions.len();
        self.diagnosis.exceptions.push(record);
        self.last_exception = Some((idx, line_no));
        if let Some(t) = tid {
            self.last_exception_by_tid.insert(t, (idx, line_no));
        }
        if is_single_step {
            self.single_step_count += 1;
            self.last_single_step_line = Some(line_no);
        }
        if is_av_dispatch {
            self.pending_info_exception = Some(idx);
        }
    }

    fn attach_registers(
        &mut self,
        line_no: usize,
        tid: Option<&str>,
        regs: BTreeMap<String, String>,
    ) {
        let target = tid
            .and_then(|t| self.last_exception_by_tid.get(t).copied())
            .or(self.last_exception);
        let Some((idx, ex_line)) = target else {
            return;
        };
        if line_no.saturating_sub(ex_line) > 40 {
            return;
        }
        if let Some(ex) = self.diagnosis.exceptions.get_mut(idx) {
            for (k, v) in regs {
                ex.context_registers.entry(k).or_insert(v);
            }
        }
    }

    fn push_missing(&mut self, entry: MissingImportOrDll) {
        let key = (
            entry.kind.clone(),
            entry.dll.clone(),
            entry.function.clone(),
        );
        if self.missing_seen.contains(&key)
            || self.diagnosis.missing_imports_or_dlls.len() >= MAX_DIAGNOSIS_ENTRIES
        {
            return;
        }
        self.missing_seen.insert(key);
        self.diagnosis.missing_imports_or_dlls.push(entry);
    }

    fn process_line(&mut self, line_no: usize, line: &str) {
        let (pid, tid, rest) = split_wine_debug_prefix(line);
        let lower = rest.to_ascii_lowercase();
        if let Some(ref t) = tid {
            self.note_thread(line_no, pid.as_deref(), t);
        }

        if lower.contains("trace:seh:") || lower.contains("sigsys_handler") {
            self.saw_seh_trace = true;
        }
        if let Some(entry) = parse_sigsys_trace_line(line_no, rest) {
            self.sigsys_entries.push(entry);
        }
        if is_wine_syscall_trace_line(&lower) {
            self.syscall_trace_lines
                .push((line_no, truncate_for_report(line, 400)));
        }
        if veh_handler_returned_continue_execution(&lower)
            && self
                .last_single_step_line
                .is_some_and(|l| line_no.saturating_sub(l) <= 40)
        {
            self.veh_pass_count += 1;
        }
        if lower.contains("dispatch_exception") {
            if let Some((idx, val)) = parse_exception_info_index(rest) {
                let target = self
                    .pending_info_exception
                    .or_else(|| self.last_exception.map(|(i, _)| i));
                if let Some(ex_idx) = target {
                    if let Some(ex) = self.diagnosis.exceptions.get_mut(ex_idx) {
                        let formatted = format_hex_u64(val);
                        match idx {
                            0 => ex.info_0 = Some(formatted),
                            1 => ex.info_1 = Some(formatted),
                            _ => {}
                        }
                    }
                }
            }
        }

        // Server replies carry the authoritative pid/tid pairing.
        if lower.contains("init_first_thread")
            || lower.contains("init_thread")
            || lower.contains("new_thread")
            || lower.contains("new_process")
        {
            if let Some(t) = extract_kv_token(rest, "tid") {
                let t = t.to_ascii_lowercase();
                // `new_thread` replies carry only the tid; the thread joins the requester's process.
                let p = extract_kv_token(rest, "pid")
                    .map(|p| p.to_ascii_lowercase())
                    .or_else(|| {
                        tid.as_ref()
                            .and_then(|req| self.tid_info.get(req))
                            .and_then(|info| info.pid.clone())
                    });
                self.note_thread(line_no, p.as_deref(), &t);
                if let (Some(p), Some(info)) = (p, self.tid_info.get_mut(&t)) {
                    info.pid = Some(p);
                }
            }
        }

        // +loaddll: `Loaded L"C:\\game\\Game.exe" at 0000000140000000: native`
        if lower.contains("loaded l\"") || (lower.contains("loaddll") && lower.contains(" at ")) {
            if let Some(path) = first_quoted_string(rest) {
                let name = windows_basename(&path);
                let base = hex_after_phrase(rest, &lower, " at ");
                if let Some(b) = base {
                    if !name.is_empty() {
                        self.loaded_modules.push((name.to_ascii_lowercase(), b));
                    }
                }
                if name.to_ascii_lowercase().ends_with(".exe") {
                    if let Some(ref t) = tid {
                        if let Some(info) = self.tid_info.get_mut(t) {
                            info.image_name.get_or_insert(name.clone());
                            if let Some(ref p) = info.pid {
                                self.pid_image.entry(p.clone()).or_insert(name.clone());
                            }
                        }
                    }
                }
            }
        }
        if (lower.contains("trace:process:") || lower.contains("create_process"))
            && (lower.contains("ntcreateuserprocess") || lower.contains("create_process"))
        {
            if let (Some(t), Some(exe)) = (tid.as_ref(), find_token_with_extension(rest, &[".exe"]))
            {
                if let Some(info) = self.tid_info.get_mut(t) {
                    info.image_name.get_or_insert(exe);
                }
            }
        }

        let is_exception_header = (lower.contains("dispatch_exception")
            || lower.contains("exception"))
            && lower.contains("code=")
            && !lower.contains("vectored");
        if is_exception_header {
            if let Some(code) = extract_kv_token(rest, "code").and_then(normalize_exception_code) {
                let addr = extract_kv_token(rest, "addr")
                    .or_else(|| extract_kv_token(rest, "ip"))
                    .and_then(parse_hex_u64);
                let ex_tid = extract_kv_token(rest, "tid")
                    .map(|t| format!("{:0>4}", t.to_ascii_lowercase()))
                    .or_else(|| tid.clone());
                self.push_exception(line_no, ex_tid, code, addr, "seh_dispatch", line);
                return;
            }
        }
        if lower.contains("unhandled page fault") {
            let addr = hex_after_phrase(rest, &lower, "at address ");
            let ex_tid = thread_id_from_text(&lower).or_else(|| tid.clone());
            self.push_exception(
                line_no,
                ex_tid,
                "c0000005".to_string(),
                addr,
                "unhandled_page_fault",
                line,
            );
            return;
        }
        if lower.contains("loader_init") && lower.contains("failed to initialize") {
            let code = extract_wine_loader_status_code(&lower)
                .filter(|c| matches!(c.as_str(), "c0000005" | "c0000142"))
                .unwrap_or_else(|| "c0000142".to_string());
            self.push_exception(line_no, tid.clone(), code, None, "loader_init", line);
            return;
        }
        if let Some(code) = extract_wine_loader_status_code(&lower) {
            if matches!(code.as_str(), "c0000005" | "c0000142")
                && (lower.contains("loader_init")
                    || lower.contains("failed to initialize")
                    || lower.contains("ldrinitialize")
                    || lower.contains("wineboot"))
            {
                let already_from_seh = self
                    .diagnosis
                    .exceptions
                    .iter()
                    .any(|e| e.exception_code == code && e.source == "seh_dispatch");
                if !already_from_seh {
                    self.push_exception(line_no, tid.clone(), code, None, "loader_status", line);
                    return;
                }
            }
        }
        if let Some(idx) = lower.find("unhandled exception") {
            let after = &rest[idx + "unhandled exception".len()..];
            let after_lower = after.to_ascii_lowercase();
            let code = if after_lower.trim_start().starts_with(':') {
                exception_code_from_description(&after_lower).map(str::to_string)
            } else {
                after
                    .split_whitespace()
                    .next()
                    .and_then(normalize_exception_code)
            };
            if let Some(code) = code {
                let addr = hex_after_phrase(rest, &lower, "at address ").or_else(|| {
                    // winedbg: `... in 64-bit code (0x000000014001234a).`
                    lower
                        .rfind("(0x")
                        .and_then(|i| parse_hex_u64(&rest[i + 1..].split(')').next().unwrap_or("")))
                });
                let ex_tid = thread_id_from_text(&lower).or_else(|| tid.clone());
                self.push_exception(line_no, ex_tid, code, addr, "unhandled_exception", line);
                return;
            }
        }
        if (lower.contains("exception") || lower.contains("status"))
            && !lower.contains("c0000135")
            && !lower.contains("c0000139")
        {
            if let Some(i) = lower.find("0xbad00") {
                if let Some(code) = normalize_exception_code(&rest[i..i + 10.min(rest.len() - i)]) {
                    self.push_exception(line_no, tid.clone(), code, None, "custom_status", line);
                    return;
                }
            }
        }

        // winedbg backtrace frame `=>0 0x000000014001234a in game (+0x1234a)`
        if lower.trim_start().starts_with("=>") {
            if let (Some(in_idx), Some(rva_idx)) = (lower.find(" in "), lower.find("(+0x")) {
                if in_idx < rva_idx {
                    let module = rest[in_idx + 4..rva_idx].trim().to_string();
                    let rva = rest[rva_idx + 2..]
                        .split(')')
                        .next()
                        .unwrap_or("")
                        .to_string();
                    if let Some((idx, _)) = self.last_exception {
                        if let Some(ex) = self.diagnosis.exceptions.get_mut(idx) {
                            if ex.module_name.is_none() && !module.is_empty() {
                                ex.module_name = Some(module);
                                ex.rva = Some(rva);
                            }
                        }
                    }
                }
            }
        }

        let regs = parse_register_tokens(rest, true);
        let mentions_dr = line_mentions_debug_registers(&lower);
        if regs.len() >= 2 {
            self.attach_registers(line_no, tid.as_deref(), regs.clone());
        }
        let ctx_kind = [
            (
                "set_thread_context",
                &[
                    "set_thread_context",
                    "ntsetcontextthread",
                    "setthreadcontext",
                ][..],
            ),
            (
                "get_thread_context",
                &[
                    "get_thread_context",
                    "ntgetcontextthread",
                    "getthreadcontext",
                ][..],
            ),
            (
                "suspend_thread",
                &["suspend_thread", "ntsuspendthread", "suspendthread"][..],
            ),
            (
                "resume_thread",
                &["resume_thread", "ntresumethread", "resumethread"][..],
            ),
        ]
        .iter()
        .find(|(_, needles)| {
            needles.iter().any(|n| {
                // Server replies (`set_thread_context() = 0 {...}`) echo the request; count requests only.
                lower.contains(n) && !lower.contains(&format!("{n}() ="))
            })
        })
        .map(|(kind, _)| *kind);
        let activity = &mut self.diagnosis.thread_context_activity;
        if let Some(kind) = ctx_kind {
            match kind {
                "set_thread_context" => activity.set_thread_context += 1,
                "get_thread_context" => activity.get_thread_context += 1,
                "suspend_thread" => activity.suspend_thread += 1,
                _ => activity.resume_thread += 1,
            }
            if activity.samples.len() < MAX_DIAGNOSIS_SAMPLES {
                activity.samples.push(LogLineSample {
                    line_number: line_no,
                    thread_id: tid.clone(),
                    kind: kind.to_string(),
                    text: truncate_for_report(line, 300),
                });
            }
        }
        if mentions_dr {
            activity.debug_register_lines += 1;
            if debug_registers_armed(&regs) {
                activity.debug_registers_armed = true;
            }
            if activity.debug_register_samples.len() < MAX_DIAGNOSIS_SAMPLES {
                activity.debug_register_samples.push(LogLineSample {
                    line_number: line_no,
                    thread_id: tid.clone(),
                    kind: "debug_registers".to_string(),
                    text: truncate_for_report(line, 300),
                });
            }
        }

        let missing_kind = if lower.contains("unimplemented function") {
            Some("unimplemented_function")
        } else if lower.contains("function not found") || lower.contains("could not find function")
        {
            Some("function_not_found")
        } else if lower.contains("c0000139") {
            Some("entrypoint_not_found")
        } else if lower.contains("module not found")
            || lower.contains("c0000135")
            || lower.contains("import_dll") && lower.contains("not found")
        {
            Some("dll_not_found")
        } else if lower.contains("import_dll") {
            Some("import_dll_error")
        } else {
            None
        };
        if let Some(kind) = missing_kind {
            let mut dll = None;
            let mut function = None;
            if kind == "unimplemented_function" {
                if let Some(i) = lower.find("unimplemented function ") {
                    let tok = rest[i + "unimplemented function ".len()..]
                        .split(|c: char| c.is_whitespace() || c == ',')
                        .next()
                        .unwrap_or("");
                    if let Some(dot) = tok.rfind('.') {
                        dll = Some(tok[..dot].to_string());
                        function = Some(tok[dot + 1..].to_string());
                    }
                }
            } else {
                if let Some(i) = lower.find("library ") {
                    dll = rest[i + "library ".len()..]
                        .split_whitespace()
                        .next()
                        .map(|s| windows_basename(s.trim_start_matches('L')))
                        .filter(|s| s.contains('.'));
                }
                if dll.is_none() {
                    dll = find_token_with_extension(rest, &[".dll", ".sys", ".drv", ".ocx"]);
                }
                if let Some(i) = lower.find("function ") {
                    let tok = rest[i + "function ".len()..]
                        .split(|c: char| c.is_whitespace() || c == ',')
                        .next()
                        .unwrap_or("")
                        .trim_matches(|c: char| matches!(c, '\'' | '"' | '`'));
                    if !tok.is_empty() && tok != "not" {
                        function = Some(tok.to_string());
                    }
                }
            }
            let needed_by = lower
                .find("needed by ")
                .and_then(|i| first_quoted_string(&rest[i..]))
                .map(|p| windows_basename(&p));
            self.push_missing(MissingImportOrDll {
                line_number: line_no,
                kind: kind.to_string(),
                dll,
                function,
                needed_by,
                text: truncate_for_report(line, 300),
            });
        }

        let driver = find_token_with_extension(rest, &[".sys"]);
        let svc_kind = if lower.contains("startservice") {
            Some("start_service")
        } else if lower.contains("openservice") {
            Some("open_service")
        } else if driver.is_some() {
            Some("driver_load")
        } else if lower.contains("winedevice") {
            Some("winedevice")
        } else if lower.contains("services.exe") {
            Some("services")
        } else {
            None
        };
        if let Some(kind) = svc_kind {
            if self.diagnosis.service_or_driver_events.len() < MAX_DIAGNOSIS_ENTRIES * 2 {
                let failed = lower.contains("fail")
                    || lower.contains("error")
                    || lower.contains("not found")
                    || lower.contains("denied")
                    || lower.contains("err:")
                    || lower.contains("c0000034")
                    || lower.contains("c000003a")
                    || lower.contains(" 1060");
                let service_name = if matches!(kind, "start_service" | "open_service") {
                    first_quoted_string(rest).filter(|s| !s.contains(['\\', '/']))
                } else {
                    driver.as_ref().map(|d| {
                        d.rsplit_once('.')
                            .map(|(s, _)| s.to_string())
                            .unwrap_or_else(|| d.clone())
                    })
                };
                self.diagnosis
                    .service_or_driver_events
                    .push(ServiceOrDriverEvent {
                        line_number: line_no,
                        kind: kind.to_string(),
                        service_name,
                        driver,
                        failed,
                        text: truncate_for_report(line, 300),
                    });
            }
        }
    }

    fn finish(mut self, instance_id: &str) -> CompatibilityLaunchDiagnosis {
        for tid in &self.tid_order {
            if let Some(mut info) = self.tid_info.remove(tid) {
                if info.image_name.is_none() {
                    if let Some(ref p) = info.pid {
                        info.image_name = self.pid_image.get(p).cloned();
                    }
                }
                self.diagnosis.processes.push(info);
            }
        }
        self.diagnosis.instance_id = instance_id.to_string();
        finalize_preceding_syscall_traces(&mut self.diagnosis, &self.syscall_trace_lines);
        if self.saw_seh_trace {
            self.diagnosis.single_step_count = Some(self.single_step_count);
            self.diagnosis.veh_pass_count = Some(self.veh_pass_count);
            finalize_seh_sigsys_analysis(&mut self.diagnosis, &self.sigsys_entries);
        }
        self.diagnosis
    }
}

/// Analyse Wine launch log text (`WINEDEBUG=+seh,+tid,+server,+loaddll,+process` or plain
/// runner output). Only the last `max_lines` lines are analysed.
pub fn analyze_wine_launch_log(
    instance_id: &str,
    log_text: &str,
    max_lines: usize,
) -> CompatibilityLaunchDiagnosis {
    let max_lines = if max_lines == 0 {
        DEFAULT_DIAGNOSE_MAX_LINES
    } else {
        max_lines
    };
    let lines: Vec<&str> = log_text.lines().collect();
    let start = lines.len().saturating_sub(max_lines);
    let mut analyzer = LaunchLogAnalyzer::default();
    for (i, line) in lines[start..].iter().enumerate() {
        analyzer.process_line(start + i + 1, line);
    }
    analyzer.diagnosis.total_lines_scanned = lines.len() - start;
    analyzer.diagnosis.first_line_number = start + 1;
    analyzer.diagnosis.truncated = start > 0;
    analyzer.finish(instance_id)
}

pub(super) fn collect_log_files(
    dir: &Path,
    depth: usize,
    out: &mut Vec<(std::time::SystemTime, PathBuf)>,
) {
    if depth > 6 {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if meta.is_dir() {
            collect_log_files(&path, depth + 1, out);
        } else if meta.is_file()
            && path
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.to_ascii_lowercase().ends_with(".log"))
        {
            let mtime = meta.modified().unwrap_or(std::time::UNIX_EPOCH);
            out.push((mtime, path));
        }
    }
}

/// Newest `*.log` / `*.err.log` under `<instanceDir>/logs` (recursively).
pub fn find_newest_instance_launch_log(inst_dir: &Path) -> Option<PathBuf> {
    let mut found = Vec::new();
    collect_log_files(&inst_dir.join("logs"), 0, &mut found);
    found
        .into_iter()
        .max_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)))
        .map(|(_, p)| p)
}

pub(super) fn read_log_tail_lossy(path: &Path) -> Result<String> {
    use std::io::{Read, Seek, SeekFrom};
    let mut file =
        fs::File::open(path).with_context(|| format!("failed to open log {}", path.display()))?;
    let len = file.metadata().map(|m| m.len()).unwrap_or(0);
    let mut skip_partial_line = false;
    if len > MAX_DIAGNOSE_LOG_READ_BYTES {
        file.seek(SeekFrom::Start(len - MAX_DIAGNOSE_LOG_READ_BYTES))?;
        skip_partial_line = true;
    }
    let mut buf = Vec::new();
    file.read_to_end(&mut buf)
        .with_context(|| format!("failed to read log {}", path.display()))?;
    let text = String::from_utf8_lossy(&buf).into_owned();
    if skip_partial_line {
        if let Some(nl) = text.find('\n') {
            return Ok(text[nl + 1..].to_string());
        }
    }
    Ok(text)
}

pub fn diagnose_compatibility_launch(
    inst_dir: &Path,
    instance_id: &str,
    log_path: Option<&str>,
    max_lines: usize,
) -> Result<CompatibilityLaunchDiagnosis> {
    let resolved = match log_path.map(str::trim).filter(|s| !s.is_empty()) {
        // The report echoes log lines, so a path outside the instance directory
        // would put another file's contents into it.
        Some(raw) => {
            let candidate = PathBuf::from(raw);
            let candidates = if candidate.is_absolute() {
                vec![candidate]
            } else {
                vec![inst_dir.join(raw), inst_dir.join("logs").join(raw)]
            };
            let found = candidates.into_iter().find(|p| p.is_file());
            match found {
                Some(p) => confine_to_roots(&p, &[inst_dir]).ok_or_else(|| {
                    anyhow::anyhow!("log_path must be inside the instance directory")
                })?,
                None => bail!("log file not found: {raw}"),
            }
        }
        None => find_newest_instance_launch_log(inst_dir).ok_or_else(|| {
            anyhow::anyhow!(
                "no .log files found under {}; pass log_path explicitly",
                inst_dir.join("logs").display()
            )
        })?,
    };
    if !resolved.is_file() {
        bail!("log file not found: {}", resolved.display());
    }
    let text = read_log_tail_lossy(&resolved)?;
    let mut diagnosis = analyze_wine_launch_log(instance_id, &text, max_lines);
    diagnosis.analyzed_log_path = Some(resolved.to_string_lossy().into_owned());
    Ok(diagnosis)
}
