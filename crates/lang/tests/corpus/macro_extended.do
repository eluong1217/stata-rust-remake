local list alpha "beta gamma" delta
local n : word count `list'
display "[`n']"
local w2 : word 2 of `list'
display "[`w2']"
local w9 : word 9 of `list'
display "[`w9']"
display "[`: word count a b c d']"
display "[`: word 3 of a b c d']"
local a c a b a c
local b a z
local u : list uniq a
display "[`u']"
local d : list dups a
display "[`d']"
local s : list sort a
display "[`s']"
local k : list sizeof a
display "[`k']"
local p : list posof "b" in a
display "[`p']"
local or : list a | b
display "[`or']"
local and : list a & b
display "[`and']"
local minus : list a - b
display "[`minus']"
local x1 a b
local x2 b a
local eq : list x1 == x2
display "[`eq']"
local same : list x1 === x2
display "[`same']"
local in : list b in a
display "[`in']"
local sp   p    q   r
local r : list retokenize sp
display "[`r']"
