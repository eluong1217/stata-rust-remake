clear
use input
tsset t
regress y i.g##c.x L.x D.x
regress y ib2.g#c.x
save expected, replace
