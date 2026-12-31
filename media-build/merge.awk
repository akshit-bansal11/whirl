# configure.txt with each @name line replaced by the system's lines of that name.
{ sub(/\r$/, "") }
NR == FNR { if ($1 == "@video") video = $2; else block[$1] = block[$1] $2 "\n"; next }
/^@/ { printf "%s", block[$1]; next }
{ sub(/@video/, video); print }
