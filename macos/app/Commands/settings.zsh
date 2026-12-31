# The app passes a path for inline reports. Finder and Terminal use its saved selection.
mynas="${0:A:h:h:h}/MacOS/mynas"
example="${0:A:h:h}/Example/mynas.conf"
pointer="$HOME/Library/Application Support/mynas/preview.json"
if (( $# )); then
    config=$1
elif [[ -e "$pointer" || -L "$pointer" ]]; then
    config=$(/usr/bin/plutil -extract configPath raw -expect string -o - "$pointer") || exit 2
    if [[ $config == '~/'* ]]; then
        config="$HOME/${config[3,-1]}"
    fi
else
    config="$HOME/.config/mynas/mynas.conf"
fi
if [[ $config != /* ]]; then
    print -u2 "Expected an absolute MyNas configuration path."
    exit 2
fi
