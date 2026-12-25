//! The maths Luau is built with: `include/kassets_maths.h` leads it here.

// Built without `.cargo/config.toml`, Luau would take those of the system, and nothing would say it.
const _: () = assert!(
    option_env!("LUAU_CXXFLAGS").is_some() && option_env!("LUAU_INCLUDE_DIRS").is_some(),
    "build it from the repository: .cargo/config.toml says how Luau is built"
);

macro_rules! given_to_luau {
    ($($name:ident = $function:ident($($x:ident),+);)+) => {
        $(
            #[unsafe(no_mangle)]
            extern "C" fn $name($($x: f64),+) -> f64 {
                libm::$function($($x),+)
            }
        )+
    };
}

given_to_luau! {
    kassets_sin = sin(x);
    kassets_cos = cos(x);
    kassets_tan = tan(x);
    kassets_asin = asin(x);
    kassets_acos = acos(x);
    kassets_atan = atan(x);
    kassets_sinh = sinh(x);
    kassets_cosh = cosh(x);
    kassets_tanh = tanh(x);
    kassets_exp = exp(x);
    kassets_log = log(x);
    kassets_log2 = log2(x);
    kassets_log10 = log10(x);
    kassets_atan2 = atan2(y, x);
    kassets_pow = pow(x, y);
}
