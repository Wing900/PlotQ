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
extern int gx_numeric_f32(
    uint32_t, const float *, const float *, size_t, float *, uint32_t *
);
#define GX_DECLARATION 1
#define GX_OK 0

/* Exercise the production ABI with distinct rounding/control/pending state
 * and errno in each thread. Restore the test caller's original state too. */
int gx_numeric_test_environment(uint32_t operation, int mode) {
    fenv_t original, before, after;
    uint32_t flags = 0;
    double input[6] = {-1., 0., 1., 0., 0., 0.};
    double output[6] = {0};
    float input_f32[6] = {-1.f, 0.f, 1.f, 0.f, 0.f, 0.f};
    float output_f32[6] = {0};
    uint32_t tiny_f32 = 1;
    uint32_t large_f32 = UINT32_C(0x7f7fffff);
    uint32_t signaling_f32 = UINT32_C(0x7f800001);
    uint64_t signaling = UINT64_C(0x7ff0000000000001);
    uint64_t tiny = 1;
    uint64_t large = UINT64_C(0x7fefffffffffffff);
    int original_errno = errno;
    int status, result = 0;

    if (feholdexcept(&original) != 0) {
        return 128;
    }
    memcpy(&input[3], &tiny, 8);
    memcpy(&input[4], &large, 8);
    memcpy(&input[5], &signaling, 8);
    memcpy(&input_f32[3], &tiny_f32, 4);
    memcpy(&input_f32[4], &large_f32, 4);
    memcpy(&input_f32[5], &signaling_f32, 4);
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
    if (mode < 4) {
        status = gx_numeric_f64(operation, input, input, 6, output, &flags);
    } else {
        status = gx_numeric_f32(operation, input_f32, input_f32, 6, output_f32, &flags);
    }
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

/* Test-only synchronous trampoline. The Rust wrapper catches unwinding before
 * returning through C; this scope restores state before rethrowing in Rust. */
int gx_numeric_test_closure(void (*callback)(void *), void *context, int mode) {
    fenv_t original, before, after;
    int original_errno = errno;
    int result = 0;
    int rounds[4] = {FE_TONEAREST, FE_DOWNWARD, FE_UPWARD, FE_TOWARDZERO};
    if (feholdexcept(&original) != 0) return 128;
    if (fesetround(rounds[mode % 4]) != 0) {
        fesetenv(&original);
        errno = original_errno;
        return 64;
    }
    feclearexcept(FE_ALL_EXCEPT);
    if (mode >= 4) feraiseexcept(FE_DIVBYZERO);
    memset(&before, 0, sizeof before);
    memset(&after, 0, sizeof after);
    fegetenv(&before);
    errno = 137;
    callback(context);
    fegetenv(&after);
    if (memcmp(&before, &after, sizeof before) != 0) result |= 1;
    if (errno != 137) result |= 2;
    fesetenv(&original);
    errno = original_errno;
    return result;
}
