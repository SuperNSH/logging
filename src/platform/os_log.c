#include <os/log.h>
#include <stdint.h>

__attribute__((visibility("hidden"))) void supernsh_logging_os_log(const char *category, uint8_t type,
                                                                   const char *message) {
    os_log_t log = os_log_create("dev.supernsh.logging", category);
    os_log_with_type(log, (os_log_type_t)type, "%{public}s", message);
}
