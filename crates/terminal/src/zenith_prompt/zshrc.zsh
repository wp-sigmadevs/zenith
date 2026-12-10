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
  setopt PROMPT_SUBST AUTO_CD HIST_IGNORE_DUPS SHARE_HISTORY
  HISTFILE="${HISTFILE:-$HOME/.zsh_history}"
  HISTSIZE=10000
  SAVEHIST=10000
  autoload -Uz compinit && compinit -C -d "${_zenith_dir}/.zcompdump" 2>/dev/null
  zstyle ':completion:*' matcher-list 'm:{a-zA-Z}={A-Za-z}'
  zstyle ':completion:*' menu select
  bindkey '^[[A' history-search-backward 2>/dev/null
  bindkey '^[[B' history-search-forward 2>/dev/null
  alias ll='ls -lah'
  alias la='ls -lAh'
  alias gs='git status'
  # Every git call below is hardened: a crafted .git/config (core.fsmonitor) or hook in an
  # untrusted project must not run code just because a terminal opened. There is no dirty-state
  # check: it would run filter drivers (filter.<drv>.clean), which a repo can point at any command.
  _zenith_precmd() {
    local branch
    branch=$(command git --no-optional-locks -c core.fsmonitor=false -c core.hooksPath=/dev/null symbolic-ref --short HEAD 2>/dev/null || command git --no-optional-locks -c core.fsmonitor=false -c core.hooksPath=/dev/null rev-parse --short HEAD 2>/dev/null)
    if [ -n "$branch" ]; then
      _zenith_git_prompt="%F{blue}git:(%F{red}${branch}%F{blue})%f "
    else
      _zenith_git_prompt=""
    fi
  }
  autoload -Uz add-zsh-hook
  add-zsh-hook precmd _zenith_precmd
  PROMPT="%(?:%F{green}➜:%F{red}➜)  %F{cyan}%c%f \${_zenith_git_prompt}"
fi
