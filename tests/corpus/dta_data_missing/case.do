clear
input byte b int i long l float f double d str5 s
 100  32740  2147483620  1.5    -2.25   "abc"
-127 -32767 -2147483647 -0.25  1e300   "hello"
   .      .           .     .      .    ""
  .a     .a          .a    .a     .a    "a"
  .m     .m          .m    .m     .m    "m"
  .z     .z          .z    .z     .z    "z"
end
save input, replace

use input, clear
describe
list, nolabel
list if missing(b), nolabel

save expected, replace
