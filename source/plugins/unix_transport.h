#pragma once
#include <cerrno>
#include <fcntl.h>
#include <spawn.h>
#include <sys/socket.h>
#include <sys/wait.h>
#include <unistd.h>

// The worker inherits only its private duplex socket and /dev/null.
class TaskProcess {
    int fd = -1;
    pid_t pid = -1;

  public:
    using Path = std::string;
    TaskProcess() = default;
    TaskProcess(const TaskProcess &) = delete;
    ~TaskProcess() { close(); }
    void close() {
        if (fd >= 0) ::close(std::exchange(fd, -1));
        if (pid <= 0) return;
        // Never signal a recycled PID if the host already reaped our child.
        if (waitpid(pid, nullptr, WNOHANG) == 0) {
            kill(pid, SIGKILL);
            while (waitpid(pid, nullptr, 0) < 0 && errno == EINTR) {}
        }
        pid = -1;
    }
    bool open(const Path &path) {
        if (pid > 0 && waitpid(pid, nullptr, WNOHANG) == 0) return true;
        close();
        int pair[2];
        if (socketpair(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0, pair)) return false;
        posix_spawn_file_actions_t actions;
        if (posix_spawn_file_actions_init(&actions)) {
            ::close(pair[0]);
            ::close(pair[1]);
            return false;
        }
        char *argv[] = {const_cast<char *>(path.c_str()), nullptr};
        bool ok = !posix_spawn_file_actions_adddup2(&actions, pair[1], STDIN_FILENO) &&
                  !posix_spawn_file_actions_adddup2(&actions, pair[1], STDOUT_FILENO) &&
                  !posix_spawn_file_actions_addopen(&actions, STDERR_FILENO, "/dev/null", O_WRONLY, 0) &&
                  !posix_spawn_file_actions_addclosefrom_np(&actions, 3) &&
                  !posix_spawn(&pid, argv[0], &actions, nullptr, argv, environ);
        posix_spawn_file_actions_destroy(&actions);
        ::close(pair[1]);
        if (ok) fd = pair[0];
        else ::close(pair[0]);
        return ok;
    }
    bool sendLine(const std::string &route) {
        auto line = route + "\n";
        return ::send(fd, line.data(), line.size(), MSG_DONTWAIT | MSG_NOSIGNAL) == static_cast<ssize_t>(line.size());
    }
    bool send(char key) {
        return ::send(fd, &key, 1, MSG_DONTWAIT | MSG_NOSIGNAL) == 1;
    }
    int receive(char *data, int size) {
        auto n = recv(fd, data, size, MSG_DONTWAIT);
        if (n < 0 && (errno == EAGAIN || errno == EINTR)) return 0;
        return n == 0 ? -1 : int(n);
    }
};
