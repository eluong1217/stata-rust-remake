clear
input byte b float x double d str5 s
  1   0.1     1.5     "ab"
 -2   2.5    -2.5     "Hello"
  .   .a      0       ""
100   1e38    1e300   "x"
 .a  -0.5     .z      "a-b"
end
save input, replace

use input, clear
generate double g_xd = x
generate double g_x_eq = x == 0.1
generate double g_x_eqf = x == float(0.1)
generate g_tenth = x * 0.1
generate double g_tenth_d = x * 0.1
generate g_sum = b + x + d
generate double g_div0 = d / 0
generate double g_pow00 = 0 ^ 0
generate double g_negpow = (-8) ^ (1/3)
generate double g_mis = .a + 1
generate double g_cmp_mis = x > 1e30
generate double g_and_mis = x & 1
generate double g_not = !x
generate g_float_big = d * 1e10
generate byte g_byte_frac = d
generate byte g_byte_big = b * 2
generate int g_int_neg = -d
generate long g_long = b * 1000000
generate double g_n = _n
generate double g_N = _N
generate double g_lag = x[_n-1]
generate double g_lead = d[_n+1]
generate double g_frac_sub = d[1.5]
generate double g_zero_sub = d[0]
generate double g_round = round(d)
generate double g_round_tenth = round(x, 0.1)
generate double g_round_neg = round(-2.5)
generate double g_mod_neg = mod(-7, 3)
generate double g_mod_negdiv = mod(7, -3)
generate double g_int = int(d)
generate double g_floor = floor(d)
generate double g_ceil = ceil(d)
generate double g_sqrt = sqrt(d)
generate double g_ln = ln(d)
generate double g_exp = exp(d)
generate double g_log10 = log10(d)
generate double g_abs = abs(d)
generate double g_min = min(b, x, d)
generate double g_max = max(b, x, d)
generate double g_missing = missing(b, s)
generate double g_cond = cond(b, 10, 20, 30)
generate double g_cond3 = cond(b, 10, 20)
generate str12 g_concat = s + "!" + s
generate g_substr = substr(s, 2, 3)
generate g_substr_neg = substr(s, -2, .)
generate double g_strlen = strlen(s)
generate g_upper = strupper(s)
generate double g_strpos = strpos(s, "l")
generate double g_real = real("1e3")
generate double g_scmp = s < "b"
save expected, replace
