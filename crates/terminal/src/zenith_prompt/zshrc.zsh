# Zenith terminal: runs the user's ~/.zshrc, then adds Zenith's prompt unless the user's own setup
# already has one (_zenith_prompt is "on" or "off"). Never changes a user file.
_zenith_dir="${ZDOTDIR:-$HOME}"
# ZDOTDIR must not leak into this shell or its children.
unset ZDOTDIR
# macOS /etc/zshrc put the history file under ZDOTDIR, i.e. in Zenith's own directory.
HISTFILE="$HOME/.zsh_history"
_zenith_prompt0="$PROMPT"
_zenith_rprompt0="$RPROMPT"
[[ -r "$HOME/.zshrc" ]] && source "$HOME/.zshrc"
# The user turned saving off (no HISTFILE, or SAVEHIST=0; macOS /etc/zshrc starts it at 1000).
_zenith_hist_off=0
[[ -n "$HISTFILE" && "$SAVEHIST" != 0 ]] || _zenith_hist_off=1
if [[ "$PROMPT" != "$_zenith_prompt0" || "$RPROMPT" != "$_zenith_rprompt0" \
  || -n "$ZSH" || -d "$HOME/.oh-my-zsh" \
  || -n "$STARSHIP_SHELL" \
  || -n "${(k)parameters[(I)POWERLEVEL9K_*]}" || ${+functions[p10k]} -ne 0 \
  || -n "$PURE_PROMPT_SYMBOL" || ${+functions[prompt_pure_setup]} -ne 0 \
  || -n "$SPACESHIP_VERSION" || ${+functions[spaceship_prompt]} -ne 0 \
  || -n "$ZPREZTODIR" || ${+functions[pmodload]} -ne 0 ]]; then
  _zenith_prompt=off
else
  _zenith_prompt=on
fi
unset _zenith_prompt0 _zenith_rprompt0
if [[ "$_zenith_prompt" == on ]]; then
  setopt PROMPT_SUBST AUTO_CD
  # A user who turned saving off (no HISTFILE, or SAVEHIST=0) keeps that: nothing about it changes.
  if (( ! _zenith_hist_off )); then
    setopt HIST_IGNORE_DUPS SHARE_HISTORY
    # Only ever raise the sizes: a smaller SAVEHIST would cut lines from the user's real file.
    (( ${HISTSIZE:-0} >= 10000 )) || HISTSIZE=10000
    (( ${SAVEHIST:-0} >= 10000 )) || SAVEHIST=10000
    (( HISTSIZE >= SAVEHIST )) || HISTSIZE=$SAVEHIST
  fi
  autoload -Uz compinit && compinit -C -d "${_zenith_dir}/.zcompdump" 2>/dev/null
  # Defaults only: anything the user's own setup already defined stays.
  zstyle -L ':completion:*' matcher-list >/dev/null 2>&1 || zstyle ':completion:*' matcher-list 'm:{a-zA-Z}={A-Za-z}'
  zstyle -L ':completion:*' menu >/dev/null 2>&1 || zstyle ':completion:*' menu select
  case "${$(bindkey '^[[A' 2>/dev/null)##* }" in
    up-line-or-history|up-line-or-search) bindkey '^[[A' history-search-backward 2>/dev/null ;;
  esac
  case "${$(bindkey '^[[B' 2>/dev/null)##* }" in
    down-line-or-history|down-line-or-search) bindkey '^[[B' history-search-forward 2>/dev/null ;;
  esac
  (( ${+aliases[ll]} || ${+functions[ll]} )) || alias ll='ls -lah'
  (( ${+aliases[la]} || ${+functions[la]} )) || alias la='ls -lAh'
  # gs is also Ghostscript: never shadow a real command.
  (( ${+aliases[gs]} || ${+functions[gs]} || ${+commands[gs]} )) || alias gs='git status'
  # git is found once, in absolute PATH entries only: an empty or relative entry must never run a
  # git that a project ships.
  _zenith_git=""
  for _zenith_d in "${path[@]}"; do
    if [[ "$_zenith_d" == /* && -f "$_zenith_d/git" && -x "$_zenith_d/git" ]]; then
      _zenith_git="$_zenith_d/git"
      break
    fi
  done
  unset _zenith_d
  # Every git call below is hardened: a crafted .git/config (core.fsmonitor) or hook in an
  # untrusted project must not run code just because a terminal opened. There is no dirty-state
  # check: it would run filter drivers (filter.<drv>.clean), which a repo can point at any command.
  _zenith_precmd() {
    local branch
    _zenith_git_prompt=""
    [[ -n "$_zenith_git" ]] || return 0
    branch=$("$_zenith_git" --no-optional-locks -c core.fsmonitor=false -c core.hooksPath=/dev/null symbolic-ref --short HEAD 2>/dev/null || "$_zenith_git" --no-optional-locks -c core.fsmonitor=false -c core.hooksPath=/dev/null rev-parse --short HEAD 2>/dev/null)
    if [ -n "$branch" ]; then
      # A % in a branch name must print as itself, not start a prompt escape.
      _zenith_git_prompt="%F{blue}git:(%F{red}${branch//\%/%%}%F{blue})%f "
    fi
  }
  autoload -Uz add-zsh-hook
  add-zsh-hook precmd _zenith_precmd
  PROMPT="%(?:%F{green}➜:%F{red}➜)  %F{cyan}%c%f \${_zenith_git_prompt}"
fi
