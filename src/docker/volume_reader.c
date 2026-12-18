// Static, single-purpose process in a scratch container. No shell, writes
// to the mount, recursive walks or filename interpretation.
#define _GNU_SOURCE
#define _FILE_OFFSET_BITS 64
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <inttypes.h>
#include <linux/openat2.h>
#include <signal.h>
#include <stdio.h>
#include <string.h>
#include <sys/stat.h>
#include <sys/syscall.h>
#include <unistd.h>

static void list(int fd) {
    DIR *dir = fdopendir(fd);
    if (!dir) {
        close(fd);
        puts("!");
        return;
    }
    int partial = 0, count = 0;
    for (;;) {
        errno = 0;
        struct dirent *entry = readdir(dir);
        if (!entry) {
            if (errno) partial = 1;
            break;
        }
        const char *name = entry->d_name;
        if (!strcmp(name, ".") || !strcmp(name, "..")) continue;
        if (++count > 50000) {
            partial = 1;
            break;
        }
        struct stat st;
        if (strchr(name, '\n') || fstatat(fd, name, &st, AT_SYMLINK_NOFOLLOW)) {
            partial = 1;
            continue;
        }
        char kind = S_ISDIR(st.st_mode) ? 'd' : S_ISREG(st.st_mode) ? 'f' : 'x';
        printf("%c %o %jd %jd %s\n", kind, st.st_mode & 07777,
               (intmax_t)st.st_size, (intmax_t)st.st_mtime, name);
    }
    closedir(dir);
    puts(partial ? "+" : ".");
}

static void send_file(int fd, off_t size) {
    printf("F%jd\n", (intmax_t)size);
    char buf[65536];
    while (size > 0) {
        ssize_t n = read(fd, buf, size < (off_t)sizeof(buf) ? (size_t)size : sizeof(buf));
        if (n <= 0 || fwrite(buf, 1, n, stdout) != (size_t)n) _exit(1);
        size -= n;
    }
    close(fd);
    puts(".");
}

static void request(int root, char op, const char *path) {
    // Pin the object before opening it for I/O. Even a concurrent replacement
    // with a FIFO, device, link or nested mount cannot redirect the read.
    struct open_how how = {
        .flags = O_PATH,
        .resolve = RESOLVE_BENEATH | RESOLVE_NO_SYMLINKS | RESOLVE_NO_XDEV,
    };
    int pin = syscall(SYS_openat2, root, *path ? path : ".", &how, sizeof(how));
    struct stat st;
    if (pin < 0 || fstat(pin, &st) ||
        (op == 'L' ? !S_ISDIR(st.st_mode) : !S_ISREG(st.st_mode))) {
        if (pin >= 0) close(pin);
        puts("!");
        return;
    }
    if (op == 'P' && st.st_size > 65536) {
        close(pin);
        puts(">");
        return;
    }
    char proc[64];
    snprintf(proc, sizeof(proc), "/proc/self/fd/%d", pin);
    int fd = open(proc, O_RDONLY);
    close(pin);
    if (fd < 0) puts("!");
    else if (op == 'L') list(fd);
    else send_file(fd, st.st_size);
}

static void stop(int unused) { (void)unused; _exit(0); }

int main(void) {
    signal(SIGTERM, stop);
    int root = open("/volume", O_PATH | O_DIRECTORY | O_NOFOLLOW);
    if (root < 0) return 1;
    char line[4100];
    while (fgets(line, sizeof(line), stdin)) {
        char *end = strchr(line, '\n');
        if (!end || end == line || !strchr("LPD", line[0])) return 1;
        *end = 0;
        request(root, line[0], line + 1);
        if (fflush(stdout)) return 1;
    }
    return 0;
}
