# Zenith terminal: runs the user's ~/.zlogin with ZDOTDIR unset and leaves it unset.
unset ZDOTDIR
[[ -r "$HOME/.zlogin" ]] && source "$HOME/.zlogin"
