local a "quoted"
display "[`a']"
local b `"has "inner" quotes"'
display `"[`b']"'
local c "one" "two"
display `"[`c']"'
local d    leading and trailing
display "[`d']"
local e \`a'
display "[`macval(e)']"
display "[`e']"
local f \$g
global g gee
display "[`macval(f)']"
display "[`f']"
display `"[`"compound"']"'
local a
display "[`a']"
