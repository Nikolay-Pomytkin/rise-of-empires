/* For comparing pictures only: the same "random" numbers in every run, so that hash maps go through what they hold in the same order. */
#include <string.h>
#include <sys/types.h>
ssize_t getrandom(void *to, size_t n, unsigned flags) { (void)flags; memset(to, 7, n); return (ssize_t)n; }
int getentropy(void *to, size_t n) { memset(to, 7, n); return 0; }
