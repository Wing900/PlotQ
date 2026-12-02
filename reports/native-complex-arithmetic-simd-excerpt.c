/* numpy/_core/src/umath/loops_arithm_fp.dispatch.c.src:236-244; commit a3d0ef1df045b858e68115001fdabc930bb3b68c */
simd_cmul_f32(npyv_f32 a, npyv_f32 b)
{
    npyv_f32 b_rev = npyv_permi128_f32(b, 1, 0, 3, 2);
    npyv_f32 a_re = npyv_permi128_f32(a, 0, 0, 2, 2);
    npyv_f32 a_im = npyv_permi128_f32(a, 1, 1, 3, 3);
    // a_im * b_im, a_im * b_re
    npyv_f32 ab_iiir = npyv_mul_f32(a_im, b_rev);
    return npyv_muladdsub_f32(a_re, b, ab_iiir);
}

/* numpy/_core/src/umath/loops_arithm_fp.dispatch.c.src:277-285; commit a3d0ef1df045b858e68115001fdabc930bb3b68c */
simd_cmul_f64(npyv_f64 a, npyv_f64 b)
{
    npyv_f64 b_rev = npyv_permi128_f64(b, 1, 0);
    npyv_f64 a_re = npyv_permi128_f64(a, 0, 0);
    npyv_f64 a_im = npyv_permi128_f64(a, 1, 1);
    // a_im * b_im, a_im * b_re
    npyv_f64 ab_iiir = npyv_mul_f64(a_im, b_rev);
    return npyv_muladdsub_f64(a_re, b, ab_iiir);
}

/* numpy/_core/src/umath/loops_arithm_fp.dispatch.c.src:511-527; commit a3d0ef1df045b858e68115001fdabc930bb3b68c */
loop_scalar:
#endif
    for (; len > 0; --len, b_src0 += b_ssrc0, b_src1 += b_ssrc1, b_dst += b_sdst) {
        const @ftype@ a_r = ((@ftype@ *)b_src0)[0];
        const @ftype@ a_i = ((@ftype@ *)b_src0)[1];
        const @ftype@ b_r = ((@ftype@ *)b_src1)[0];
        const @ftype@ b_i = ((@ftype@ *)b_src1)[1];
    #if @is_mul@
        ((@ftype@ *)b_dst)[0] = a_r*b_r - a_i*b_i;
        ((@ftype@ *)b_dst)[1] = a_r*b_i + a_i*b_r;
    #else
        ((@ftype@ *)b_dst)[0] = a_r @OP@ b_r;
        ((@ftype@ *)b_dst)[1] = a_i @OP@ b_i;
    #endif
    }
}


