clear
input byte id float x
  1   1.5
  2   2.5
  3   3.5
end
save input, replace

use input, clear
scalar a = 3
scalar b = a * 2 + 1
scalar list a b
scalar list
generate y = x * scalar(b)
count
return list
assert id > 0
capture noisily assert id > 1
assert r(N) == 3
scalar drop a
matrix A = (1, 2 \ 3, 4)
matrix list A
matrix B = A'
matrix list B
matrix C = A * B + I(2)
matrix list C
matrix D = (1.5, 2.25)
matrix list D
capture noisily matrix E = A * D
ereturn list
