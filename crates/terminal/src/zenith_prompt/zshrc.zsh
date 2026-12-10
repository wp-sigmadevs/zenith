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
  # Nerd Font glyphs as raw UTF-8 bytes, so defining them needs no UTF-8 locale (measuring them
  # does): U+E0B0 and U+E0B2 powerline arrows, U+E0A0 branch, U+F179 apple, U+F07C folder, U+F017 clock.
  _zenith_g_arrow=$'\xee\x82\xb0' _zenith_g_larrow=$'\xee\x82\xb2' _zenith_g_branch=$'\xee\x82\xa0'
  _zenith_g_apple=$'\xef\x85\xb9' _zenith_g_folder=$'\xef\x81\xbc' _zenith_g_clock=$'\xef\x80\x97'
  # Stash count into REPLY, read from files only (no git process): the nearest .git is a directory,
  # or a file "gitdir: <path>" (worktree, submodule) whose "commondir" names the shared directory
  # that holds logs/refs/stash. Every read is bounded (a repo can ship a huge file): 4 KiB for a
  # first line, 64 KiB for the stash log (real lines are ~200 bytes, so 99 fit); the count stops at 99.
  zmodload -F zsh/system b:sysread 2>/dev/null
  _zenith_stashes() {
    emulate -L zsh
    local d=$PWD g="" line="" buf="" n=0
    REPLY=0
    (( ${+builtins[sysread]} )) || return 0
    while [[ -n "$d" ]]; do
      if [[ -d "$d/.git" ]]; then
        g="$d/.git"
        break
      elif [[ -f "$d/.git" && -r "$d/.git" ]]; then
        { builtin sysread -s 4096 buf } < "$d/.git" 2>/dev/null
        line="${buf%%$'\n'*}"
        [[ "$line" == "gitdir: "* ]] || return 0
        g="${line#gitdir: }"
        [[ "$g" == /* ]] || g="$d/$g"
        break
      fi
      [[ "$d" == / ]] && return 0
      d="${d:h}"
    done
    [[ -n "$g" ]] || return 0
    if [[ -f "$g/commondir" && -r "$g/commondir" ]]; then
      buf=""
      { builtin sysread -s 4096 buf } < "$g/commondir" 2>/dev/null
      line="${buf%%$'\n'*}"
      if [[ -n "$line" ]]; then
        [[ "$line" == /* ]] && g="$line" || g="$g/$line"
      fi
    fi
    [[ -f "$g/logs/refs/stash" && -r "$g/logs/refs/stash" ]] || return 0
    buf=""
    { builtin sysread -s 65536 buf } < "$g/logs/refs/stash" 2>/dev/null
    n=${#${buf//[^$'\n']/}}
    (( n > 99 )) && n=99
    REPLY=$n
  }
  # Every git call below is hardened: a crafted .git/config (core.fsmonitor) or hook in an
  # untrusted project must not run code just because a terminal opened. There is no dirty-state
  # check: it would run filter drivers (filter.<drv>.clean), which a repo can point at any command.
  # The prompt strings are fixed; only the variables below carry repo and path text, with every
  # % doubled and control characters replaced, so nothing in them is ever read as an escape.
  _zenith_precmd() {
    # Under PROMPT_BANG a "!" is the history number: double it then (before emulate resets options).
    local pb=0 branch="" shown="" suffix="" bg=70 gw=0 max d s head last lead REPLY
    [[ -o prompt_bang ]] && pb=1
    emulate -L zsh
    local w=${COLUMNS:-80} bmax
    local -a parts
    _zenith_git_prompt=""
    _zenith_tail="%k%F{31}${_zenith_g_arrow}%f "
    if [[ -n "$_zenith_git" ]]; then
      branch=$("$_zenith_git" --no-optional-locks -c core.fsmonitor=false -c core.hooksPath=/dev/null symbolic-ref --short HEAD 2>/dev/null)
      if [[ -z "$branch" ]]; then
        branch=$("$_zenith_git" --no-optional-locks -c core.fsmonitor=false -c core.hooksPath=/dev/null rev-parse --short HEAD 2>/dev/null)
        branch="${branch[1,7]}"
      fi
    fi
    if [[ -n "$branch" ]]; then
      branch="${branch//[[:cntrl:]]/?}"
      (( bmax = w / 4 < 10 ? 10 : (w / 4 > 40 ? 40 : w / 4) ))
      (( ${(m)#branch} > bmax )) && branch="${branch[1,bmax-1]}…"
      _zenith_stashes
      if (( REPLY > 0 )); then
        suffix=" *$REPLY"
        bg=178
      fi
      gw=$(( ${(m)#branch} + ${#suffix} + 5 ))
      shown="${branch//\%/%%}"
      (( pb )) && shown="${shown//!/!!}"
      _zenith_git_prompt="%K{$bg}%F{31}${_zenith_g_arrow}%F{0} ${_zenith_g_branch} ${shown}${suffix} "
      _zenith_tail="%k%F{$bg}${_zenith_g_arrow}%f "
    fi
    # The left prompt stays under about half the terminal: the middle of a long path becomes "…".
    (( max = w / 2 - 12 - gw ))
    (( max < 8 )) && max=8
    d="${(%):-%~}"
    d="${d//[[:cntrl:]]/?}"
    if (( ${(m)#d} > max )); then
      parts=("${(@s:/:)d}")
      parts=("${(@)parts:#}")
      lead=""
      [[ "$d" == /* ]] && lead="/"
      s="${lead}${parts[1]}/…/${parts[-2]}/${parts[-1]}"
      (( ${#parts} < 4 || ${(m)#s} > max )) && s="…/${parts[-1]}"
      (( ${(m)#s} > max )) && s="…${parts[-1][-max,-1]}"
      d="$s"
    fi
    if [[ "$d" == */* ]]; then
      head="${d%/*}/"
      last="${d##*/}"
    else
      head=""
      last="$d"
    fi
    head="${head//\%/%%}" last="${last//\%/%%}"
    (( pb )) && head="${head//!/!!}" last="${last//!/!!}"
    _zenith_dir="%F{250}${head}%B%F{255}${last}%b"
  }
  autoload -Uz add-zsh-hook
  add-zsh-hook precmd _zenith_precmd
  # Rainbow look: apple, folder and path, git branch with *N stashes; right side: result, clock.
  PROMPT=" %K{252}%F{232}${_zenith_g_apple} %K{31}%F{252}${_zenith_g_arrow}%F{254} ${_zenith_g_folder} \${_zenith_dir} \${_zenith_git_prompt}\${_zenith_tail}"
  RPROMPT="%(?:%F{70}✔:%F{196}✘ %?) %F{254}${_zenith_g_larrow}%K{254}%F{0} %D{%I:%M:%S %p} ${_zenith_g_clock} %k%f"
fi
