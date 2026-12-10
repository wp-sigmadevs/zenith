# Zenith terminal: first startup file zsh reads while ZDOTDIR points here. It runs the user's own
# ~/.zshenv with ZDOTDIR unset (so their file sees the usual value), then puts ZDOTDIR back,
# unexported, so zsh goes on to read the rest of Zenith's files. If the user's .zshenv set its own
# ZDOTDIR, zsh reads their files from there and Zenith steps aside.
_zenith_dir="${ZDOTDIR:-$HOME}"
unset ZDOTDIR
[[ -r "$HOME/.zshenv" ]] && source "$HOME/.zshenv"
(( ${+ZDOTDIR} )) || ZDOTDIR="$_zenith_dir"
