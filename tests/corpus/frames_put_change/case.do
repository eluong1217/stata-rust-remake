clear
input g y x
1 2 1
1 4 2
2 5 3
2 7 4
end
pwf
frame put y x if g == 2, into(twos)
frames dir
frame change twos
pwf
list
frame create scratch
frame change scratch
frame change default
frame drop scratch
frame drop twos
frame change nosuch
frame drop default
frame put y, into(default)
frames dir
