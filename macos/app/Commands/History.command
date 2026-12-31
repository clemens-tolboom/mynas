#!/bin/zsh -f
source "${0:A:h}/settings.zsh" || exit 2
exec "$mynas" --config "$config" summary --list
