# MSIME typing-tatoeba-v1.tsv, test split only. Use one complete Han sentence
# per row, removing just its final punctuation. No samples are bundled.
BEGIN { FS=OFS="\t" }
$3=="test" {
    n=split($5,tokens," "); text=keys=""
    for(i=1;i<=n;i++) {
        if(i==n && tokens[i]~/^~(。|！|？)$/) break
        if(split(tokens[i],part,"=")!=2 || part[2]!~/^[a-z']+$/) next
        keys=keys part[2]; text=text part[1]
    }
    original=$4; sub(/(。|！|？)$/,"",original); gsub(/'/,"",keys)
    if(text==original && length(keys)>=4 && length(keys)<=32 && !seen[keys]++) {
        print "tatoeba",keys,text
        if(++used==100) exit
    }
}
END { if(used!=100) exit 1 }
