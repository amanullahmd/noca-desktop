"""Which actions run without a question. Everything that is not listed here asks the person first.

NVIDIA's own rule asks before every browser call and every command. This one lets harmless things pass:
looking, scrolling, opening a web page, and opening a program by its name."""
import re

FREE = {
    "computer_action": {"scroll", "scroll_delta", "move_pointer", "focus"},
    "browser": {"init", "navigate", "back", "refresh", "content", "state", "scroll", "scroll_to_text", "dropdown_options",
                "new_tab", "switch_tab", "download_status", "download_progress", "downloads"},
}
# "Start-Process slack" or "Get-Process": one plain command, no arguments that start something, no paths, no chaining.
SIMPLE = re.compile(r"""\s*(?:(?:start-process|start)\s+(?:-filepath\s+)?(["']?)(?:[a-z0-9][a-z0-9 ._-]*:?|https?://[a-z0-9.-]+(?:/[\w./?=%+~#:@,-]*)?)\1"""
                    r"""|(?:get-(?:process|childitem|date|startapps|service|location)|dir|ls|pwd|whoami)\b[^;|&<>`$(){}\r\n]*)\s*""", re.I)
DANGER = re.compile(r"\b(rm|del|erase|rmdir|rd|format|shutdown|kill|taskkill|reg|regedit|sc|winget|choco|msiexec|curl|wget|"
                    r"logoff|mshta|wscript|cscript|(?:remove|restart|stop|set|new|invoke|send|clear)-\w+)\b", re.I)


def harmless(tool, args):
    if tool == "terminal":
        text = args.get("shell_command") or ""
        return args.get("command") in ("run", "run_async") and bool(SIMPLE.fullmatch(text)) and ("://" in text or not DANGER.search(text))
    actions = args.get("actions") if tool == "computer_action" else [args]
    if tool not in FREE or not isinstance(actions, list) or not actions: return False
    return all(isinstance(a, dict) and (a.get("action") if tool == "computer_action" else a.get("command")) in FREE[tool]
               and (not a.get("url") or re.match(r"https?://", str(a["url"]), re.I)) for a in actions)
