# Zenith terminal: runs the user's ~/.zprofile with ZDOTDIR unset, then puts it back.
_zenith_dir="${ZDOTDIR:-$HOME}"
unset ZDOTDIR
[[ -r "$HOME/.zprofile" ]] && source "$HOME/.zprofile"
(( ${+ZDOTDIR} )) || ZDOTDIR="$_zenith_dir"
