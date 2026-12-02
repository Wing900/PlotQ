/* Compiled only by the test-hooks feature. */
#include <errno.h>
#include <fenv.h>
#include <stddef.h>
#include <stdint.h>
#include <string.h>

#ifdef _MSC_VER
#pragma fenv_access(on)
#else
#pragma STDC FENV_ACCESS ON
#endif

extern int gx_numeric_f64(
    uint32_t, const double *, const double *, size_t, double *, uint32_t *
);
#define GX_DECLARATION 1
#define GX_OK 0

/* Exercise the production ABI with distinct rounding/control/pending state
 * and errno in each thread. Restore the test caller's original state too. */
int gx_numeric_test_environment(uint32_t operation, int mode) {
    fenv_t original, before, after;
    uint32_t flags = 0;
    double input[5] = {-1., 0., 1., 0., 0.};
    double output[5] = {0};
    uint64_t tiny = 1;
    uint64_t large = UINT64_C(0x7fefffffffffffff);
    int original_errno = errno;
    int status, result = 0;

    if (feholdexcept(&original) != 0) {
        return 128;
    }
    memcpy(&input[3], &tiny, 8);
    memcpy(&input[4], &large, 8);
    if (fesetround(mode % 2 ? FE_DOWNWARD : FE_UPWARD) != 0) {
        fesetenv(&original);
        return 64;
    }
    feclearexcept(FE_ALL_EXCEPT);
    switch (mode % 4) {
    case 0:  feraiseexcept(FE_INVALID); break;
    case 1:  feraiseexcept(FE_DIVBYZERO); break;
    case 2:  feraiseexcept(FE_UNDERFLOW | FE_OVERFLOW); break;
    default: feraiseexcept(FE_ALL_EXCEPT); break;
    }
    memset(&before, 0, sizeof before);
    memset(&after, 0, sizeof after);
    fegetenv(&before);
    errno = 137;
    status = gx_numeric_f64(operation, input, input, 5, output, &flags);
    fegetenv(&after);
    if (memcmp(&before, &after, sizeof before) != 0) {
        result |= 1;
    }
    if (errno != 137) {
        result |= 2;
    }
    if (status != (operation == 999 ? GX_DECLARATION : GX_OK)) {
        result |= 4;
    }
    fesetenv(&original);
    errno = original_errno;
    return result;
}
