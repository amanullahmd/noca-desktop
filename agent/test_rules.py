import pytest
from rules import harmless

run = lambda c: ("terminal", {"command": "run", "shell_command": c})
act = lambda *a: ("computer_action", {"state_id": "x", "actions": list(a)})
web = lambda **a: ("browser", a)


@pytest.mark.parametrize("call", [
    web(command="navigate", url="https://example.com"), web(command="content"), web(command="state"),
    act({"action": "scroll"}), act({"action": "move_pointer"}, {"action": "scroll"}),
    run("Start-Process slack"), run('Start-Process "slack:"'), run("start notepad"), run("Get-Process"), run("Start-Process https://example.com/a?b=c"), run('Start-Process "https://example.com/set-up"'), run(r"Get-ChildItem C:\Users"), run("ls"),
])
def test_runs_right_away(call):
    assert harmless(*call)


@pytest.mark.parametrize("call", [
    web(command="navigate", url="file:///C:/secret.txt"), web(command="navigate", url="javascript:alert(1)"),
    web(command="click", index=3), web(command="input", index=3, text="x"), web(command="clipboard_read"), web(command="unknown"),
    act(), act({"action": "click"}), act({"action": "scroll"}, {"action": "click"}), act({"action": "type_text", "text": "x"}),
    act({"action": "hotkey", "keys": ["ctrl", "v"]}), act("scroll"), ("computer_action", {}), ("mcp_tool", {}), ("local_file", {"command": "write"}),
    run("Remove-Item x"), run("Start-Process slack; Remove-Item x"), run("Start-Process slack\nRemove-Item x"), run("start slack & del x"),
    run('Start-Process cmd -ArgumentList "/c del x"'), run(r"Start-Process C:\x\y.exe"), run("start shutdown"), run("dir | iex"),
    run("ls $(rm x)"), run("Get-Process > x.txt"), run(""), run("Start-Process https://a.de; del x"), run("start https://a.de&calc"), run("Start-Process https://a.de & del x"), run("Start-Process file:///C:/x"), run("Start-Process https://a.de\ndel x"), ("terminal", {"command": "write_file", "path": "a", "content": "x"}),
    ("terminal", {"command": "read_file", "path": "a"}),
])
def test_asks_first(call):
    assert not harmless(*call)
