# Convert an external MSIME typing-chat TSV, preserving test order. Only use
# complete Han messages whose tokens account for every character.
BEGIN { FS=OFS="\t" }
$3 == "test" {
    n=split($5,words," "); text=keys=""
    for(i=1;i<=n;i++) {
        if(split(words[i],part,"=")!=2 || part[2]!~/^[a-z']+$/) next
        text=text part[1]; keys=keys part[2]
    }
    gsub(/'/,"",keys)
    if(text==$4 && length(keys)>=4 && length(keys)<=32) {
        # The first 40 served as development examples. Report the rest separately.
        used++
        print (used <= 40 ? "chat" : "holdout"),keys,text
    }
}
END { if(!used) exit 1 }
