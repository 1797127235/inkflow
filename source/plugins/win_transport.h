#pragma once
#include <windows.h>
#include <algorithm>
#include <vector>

class TaskProcess {
    HANDLE process{}, input{}, output{};
    struct Pipe {
        HANDLE reader{}, writer{};
        ~Pipe() {
            if (reader) CloseHandle(reader);
            if (writer) CloseHandle(writer);
        }
        bool create(bool inheritRead) {
            SECURITY_ATTRIBUTES sa{sizeof(sa), nullptr, TRUE};
            return CreatePipe(&reader, &writer, &sa, 0) &&
                SetHandleInformation(inheritRead ? writer : reader, HANDLE_FLAG_INHERIT, 0);
        }
    };
  public:
    using Path = std::wstring;
    TaskProcess() = default;
    TaskProcess(const TaskProcess &) = delete;
    ~TaskProcess() { close(); }
    void close() {
        if (process) {
            TerminateProcess(process, 0);
            CloseHandle(std::exchange(process, nullptr));
            CloseHandle(input);
            CloseHandle(output);
        }
    }
    bool open(const Path &path) {
        if (process && WaitForSingleObject(process, 0) == WAIT_TIMEOUT) return true;
        close();
        Pipe in, out;
        if (!in.create(true) || !out.create(false)) return false;
        STARTUPINFOEXW si{};
        si.StartupInfo.cb = sizeof(si);
        si.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
        si.StartupInfo.hStdInput = in.reader;
        si.StartupInfo.hStdOutput = out.writer;
        HANDLE handles[]{in.reader, out.writer};
        SIZE_T size{};
        InitializeProcThreadAttributeList(nullptr, 1, 0, &size);
        std::vector<unsigned char> attrs(size);
        si.lpAttributeList = reinterpret_cast<LPPROC_THREAD_ATTRIBUTE_LIST>(attrs.data());
        if (!InitializeProcThreadAttributeList(si.lpAttributeList, 1, 0, &size)) return false;
        PROCESS_INFORMATION pi{};
        bool ok = UpdateProcThreadAttribute(si.lpAttributeList, 0, PROC_THREAD_ATTRIBUTE_HANDLE_LIST,
            handles, sizeof(handles), nullptr, nullptr) &&
            CreateProcessW(path.c_str(), nullptr, nullptr, nullptr, TRUE,
                CREATE_NO_WINDOW | EXTENDED_STARTUPINFO_PRESENT, nullptr, nullptr, &si.StartupInfo, &pi);
        DeleteProcThreadAttributeList(si.lpAttributeList);
        if (!ok) return false;
        CloseHandle(pi.hThread);
        process = pi.hProcess;
        input = std::exchange(in.writer, nullptr);
        output = std::exchange(out.reader, nullptr);
        return true;
    }
    bool sendLine(const std::string &route) {
        auto line = route + "\n";
        DWORD n{};
        return WriteFile(input,line.data(),DWORD(line.size()),&n,nullptr) && n==line.size();
    }
    bool send(char key) {
        DWORD n{};
        return WriteFile(input, &key, 1, &n, nullptr) && n == 1;
    }
    int receive(char *data, int size) {
        DWORD n{};
        if (!PeekNamedPipe(output, nullptr, 0, nullptr, &n, nullptr)) return -1;
        if (!n) return 0;
        return ReadFile(output, data, std::min(n, DWORD(size)), &n, nullptr) ? int(n) : -1;
    }
};
