/* One snapshot or one reviewed operation in the current Windows session.
 * Only base names leave the process. Windows handles never cross the bridge. */
#define _WIN32_WINNT 0x0a00
#include <windows.h>
#include <tlhelp32.h>
#include <winsvc.h>
#include <stdio.h>
#include <stdint.h>
#include <wchar.h>

static void string(const WCHAR *s)
{
    putchar('"');
    for (; *s; ++s) {
        if (*s < 32 || *s >= 127 || *s == '\\' || *s == '"') printf("\\u%04x", (unsigned)*s);
        else putchar(*s);
    }
    putchar('"');
}

static ULONGLONG ticks(FILETIME value)
{
    return ((ULONGLONG)value.dwHighDateTime << 32) | value.dwLowDateTime;
}

static ULONGLONG birth(HANDLE process, ULONGLONG *cpu)
{
    FILETIME start, exit, kernel, user;
    if (!process || !GetProcessTimes(process, &start, &exit, &kernel, &user)) return 0;
    if (cpu) *cpu = ticks(kernel) + ticks(user);
    return ticks(start);
}

typedef struct {
    SC_HANDLE manager;
    ENUM_SERVICE_STATUS_PROCESSW *rows;
    DWORD count;
    BOOL complete;
} Services;

static Services services(void)
{
    Services s = {0};
    DWORD need = 0, resume = 0;
    s.manager = OpenSCManagerW(NULL, NULL, SC_MANAGER_ENUMERATE_SERVICE | SC_MANAGER_CONNECT);
    if (!s.manager) return s;
    DWORD capacity = 256 * 1024;
    s.rows = calloc(1, capacity);
    if (s.rows) s.complete = EnumServicesStatusExW(s.manager, SC_ENUM_PROCESS_INFO,
        SERVICE_WIN32, SERVICE_STATE_ALL, (BYTE *)s.rows, capacity, &need, &s.count, &resume, NULL);
    if (!s.complete) s.count = 0;
    return s;
}

static int can_end(const Services *s, DWORD pid, HANDLE process)
{
    if (!s->complete || !process || !pid || pid == GetCurrentProcessId()) return 0;
    for (DWORD i = 0; i < s->count; ++i)
        if (s->rows[i].ServiceStatusProcess.dwProcessId == pid) return 0;
    WCHAR path[4096], windows[MAX_PATH + 1];
    DWORD len = ARRAYSIZE(path), n = GetWindowsDirectoryW(windows, ARRAYSIZE(windows));
    if (!n || n >= ARRAYSIZE(windows) || !QueryFullProcessImageNameW(process, 0, path, &len)) return 0;
    if (!_wcsnicmp(path, windows, n) && (path[n] == '\\' || path[n] == '/')) return 0;
    BOOL critical = FALSE;
    if (IsProcessCritical(process, &critical) && critical) return 0;
    return WaitForSingleObject(process, 0) == WAIT_TIMEOUT;
}

static BOOL can_stop(const SERVICE_STATUS_PROCESS *state)
{
    return state->dwProcessId && state->dwCurrentState == SERVICE_RUNNING &&
        (state->dwControlsAccepted & SERVICE_ACCEPT_STOP) && (state->dwServiceType & SERVICE_WIN32);
}

/* The Mac runtime does not expose another process's resident set. Count
 * committed private regions, excluding reservations, files and shared pages.
 * Never return a partial sum or hold the session lock on a long walk. */
static BOOL private_commit(HANDLE process, ULONGLONG deadline, ULONGLONG *bytes)
{
    ULONG_PTR address = 0;
    MEMORY_BASIC_INFORMATION info;
    ULONGLONG total = 0;
    while (GetTickCount64() < deadline) {
        if (!VirtualQueryEx(process, (void *)address, &info, sizeof(info))) {
            if (!address || GetLastError() != ERROR_INVALID_PARAMETER ||
                WaitForSingleObject(process, 0) != WAIT_TIMEOUT) return FALSE;
            *bytes = total;
            return TRUE;
        }
        if (info.State == MEM_COMMIT && info.Type == MEM_PRIVATE) total += info.RegionSize;
        ULONG_PTR next = (ULONG_PTR)info.BaseAddress + info.RegionSize;
        if (next <= address) return FALSE;
        address = next;
    }
    return FALSE;
}

static int list(const Services *s)
{
    HANDLE snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
    if (snap == INVALID_HANDLE_VALUE) return 1;
    PROCESSENTRY32W entry = {0};
    entry.dwSize = sizeof(entry);
    ULONGLONG deadline = GetTickCount64() + 2000;
    int comma = 0;
    printf("{\"processes\":[");
    if (Process32FirstW(snap, &entry)) do {
        DWORD pid = entry.th32ProcessID;
        if (!pid || pid == GetCurrentProcessId()) continue;
        HANDLE process = OpenProcess(SYNCHRONIZE | PROCESS_QUERY_INFORMATION, FALSE, pid);
        if (!process) process = OpenProcess(SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION, FALSE, pid);
        ULONGLONG cpu = 0, stamp = birth(process, &cpu);
        ULONGLONG now = GetTickCount64();
        if (comma++) putchar(',');
        printf("{\"pid\":%lu,\"started\":\"%016llx\",\"name\":", pid, stamp);
        const WCHAR *name = wcsrchr(entry.szExeFile, '\\');
        string(name ? name + 1 : entry.szExeFile);
        if (stamp) {
            printf(",\"cpu_100ns\":%llu,\"sample_ms\":%llu", cpu, now);
            ULONGLONG memory;
            if (private_commit(process, deadline, &memory))
                printf(",\"private_bytes\":%llu", memory);
        }
        printf(",\"allowed\":%s}", stamp && can_end(s, pid, process) ? "true" : "false");
        if (process) CloseHandle(process);
    } while (Process32NextW(snap, &entry));
    CloseHandle(snap);
    printf("],\"services_available\":%s,\"services\":[", s->complete ? "true" : "false");
    for (DWORD i = 0; i < s->count; i++) {
        const ENUM_SERVICE_STATUS_PROCESSW *row = &s->rows[i];
        const SERVICE_STATUS_PROCESS *v = &row->ServiceStatusProcess;
        HANDLE process = v->dwProcessId ? OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, v->dwProcessId) : NULL;
        ULONGLONG stamp = birth(process, NULL);
        if (i) putchar(',');
        printf("{\"pid\":%lu,\"started\":\"%016llx\",\"state\":%lu,\"name\":", v->dwProcessId, stamp, v->dwCurrentState);
        string(row->lpServiceName);
        printf(",\"allowed\":%s}", stamp && can_stop(v) ? "true" : "false");
        if (process) CloseHandle(process);
    }
    puts("]}");
    return 0;
}

static int act(const Services *s, DWORD pid, ULONGLONG stamp, const WCHAR *name, BOOL stop)
{
    if (!pid || !stamp || !s->complete) return 2;
    HANDLE process = OpenProcess(SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION |
                                 (stop ? 0 : PROCESS_TERMINATE), FALSE, pid);
    if (!process) return 2;
    int result = 2;
    if (birth(process, NULL) != stamp || WaitForSingleObject(process, 0) != WAIT_TIMEOUT) goto done;
    if (stop) {
        SC_HANDLE service = OpenServiceW(s->manager, name, SERVICE_QUERY_STATUS | SERVICE_STOP);
        if (!service) goto done;
        SERVICE_STATUS_PROCESS state;
        SERVICE_STATUS reply;
        DWORD needed;
        if (QueryServiceStatusEx(service, SC_STATUS_PROCESS_INFO, (BYTE *)&state, sizeof(state), &needed)
            && state.dwProcessId == pid && can_stop(&state))
            result = ControlService(service, SERVICE_CONTROL_STOP, &reply) ? 0 : 1;
        CloseServiceHandle(service);
    } else {
        WCHAR path[4096];
        DWORD size = ARRAYSIZE(path);
        if (can_end(s, pid, process) && QueryFullProcessImageNameW(process, 0, path, &size)) {
            WCHAR *base = wcsrchr(path, '\\');
            if (base && !_wcsicmp(base + 1, name)) result = TerminateProcess(process, 1) ? 0 : 1;
        }
    }
done:
    CloseHandle(process);
    return result;
}

int wmain(int argc, WCHAR **argv)
{
    Services s = services();
    int result = 1;
    if (argc == 2 && !wcscmp(argv[1], L"tasks")) result = list(&s);
    if (argc == 5 && (!wcscmp(argv[1], L"end-task") || !wcscmp(argv[1], L"stop-service")))
        result = act(&s, wcstoul(argv[2], NULL, 10), wcstoull(argv[3], NULL, 16), argv[4], !wcscmp(argv[1], L"stop-service"));
    if (s.manager) CloseServiceHandle(s.manager);
    free(s.rows);
    return result;
}
