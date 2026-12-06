clear
input byte b float x double d
  1   0.1     1.5
 -2   2.5    -2.5
  .   .a      0
100   1e38    1e300
 .a  -0.5     .z
end
save input, replace

use input, clear
summarize
summarize, detail
summarize x if x > 0
save expected, replace
