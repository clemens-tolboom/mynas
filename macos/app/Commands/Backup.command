#!/bin/zsh -f
source "${0:A:h}/settings.zsh" || exit 2
if [[ "$config" -ef "$example" ]]; then
    print -u2 "The example configuration is preview-only."
    exit 2
fi
exec "$mynas" --config "$config" schedule --run
