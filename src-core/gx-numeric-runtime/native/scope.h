/* Shared private status/environment ABI for callback-free native kernels. */
#ifndef GX_NUMERIC_SCOPE_H
#define GX_NUMERIC_SCOPE_H
#include <errno.h>
#include <fenv.h>
#include <stdint.h>

#ifdef _MSC_VER
#pragma fenv_access(on)
#else
#pragma STDC FENV_ACCESS ON
#endif

enum {
    GX_OK = 0,
    GX_DECLARATION = 1,
    GX_SAVE_ENV = 2,
    GX_RESTORE_ENV = 3
};

static uint32_t status_bits(int flags) {
    return ((flags & FE_DIVBYZERO) ? 1u : 0u) |
           ((flags & FE_OVERFLOW) ? 2u : 0u) |
           ((flags & FE_UNDERFLOW) ? 4u : 0u) |
           ((flags & FE_INVALID) ? 8u : 0u);
}

/* Unary, binary and ternary calls share exactly one environment lifecycle. */
typedef struct {
    fenv_t saved;
    int saved_errno;
} gx_scope;

static int gx_scope_begin(gx_scope *scope) {
    scope->saved_errno = errno;
    if (feholdexcept(&scope->saved) != 0) {
        errno = scope->saved_errno;
        return GX_SAVE_ENV;
    }
    return GX_OK;
}

static int gx_scope_finish(gx_scope *scope, uint32_t *flags) {
    int pending = fetestexcept(FE_ALL_EXCEPT);
    int restored = fesetenv(&scope->saved);
    errno = scope->saved_errno;
    *flags = status_bits(pending);
    return restored == 0 ? GX_OK : GX_RESTORE_ENV;
}

#endif
