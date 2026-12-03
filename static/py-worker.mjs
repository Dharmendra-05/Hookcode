import { loadPyodide } from "https://cdn.jsdelivr.net/pyodide/v314.0.8/full/pyodide.mjs";

const PYODIDE_INDEX = "https://cdn.jsdelivr.net/pyodide/v314.0.8/full/";
const MAX_CODE = 2_000;
const MAX_OUTPUT = 2_000;
let runtimePromise;

self.onmessage = async ({ data }) => {
  const { id, code } = data || {};
  if (typeof code !== "string" || code.length > MAX_CODE) {
    self.postMessage({ id, error: `Keep the code under ${MAX_CODE} characters.` });
    return;
  }
  try {
    self.postMessage({ id, state: "loading" });
    runtimePromise ||= loadPyodide({ indexURL: PYODIDE_INDEX });
    const pyodide = await runtimePromise;
    pyodide.globals.set("__hookcode_source", code);
    self.postMessage({ id, state: "running" });
    const output = await pyodide.runPythonAsync(`
import ast
from contextlib import redirect_stdout

_hook_tree = ast.parse(__hookcode_source)
_hook_blocked_nodes = (
    ast.Import, ast.ImportFrom, ast.Attribute, ast.ClassDef, ast.Global,
    ast.Nonlocal, ast.With, ast.AsyncWith, ast.Try, ast.Raise, ast.Lambda,
    ast.Await, ast.AsyncFor, ast.AsyncFunctionDef, ast.ListComp, ast.SetComp,
    ast.DictComp, ast.GeneratorExp,
)
_hook_blocked_names = {
    "__import__", "eval", "exec", "compile", "open", "input", "getattr",
    "setattr", "delattr", "globals", "locals", "vars", "breakpoint",
}
for _hook_node in ast.walk(_hook_tree):
    if isinstance(_hook_node, _hook_blocked_nodes):
        raise ValueError("That Python feature is disabled in the practice runner.")
    if isinstance(_hook_node, ast.Name) and (
        _hook_node.id.startswith("__") or _hook_node.id in _hook_blocked_names
    ):
        raise ValueError("That Python name is disabled in the practice runner.")
    if isinstance(_hook_node, ast.Constant):
        if isinstance(_hook_node.value, int) and abs(_hook_node.value) > 100000:
            raise ValueError("Keep numeric constants at or below 100,000.")
        if isinstance(_hook_node.value, str) and len(_hook_node.value) > ${MAX_OUTPUT}:
            raise ValueError("Keep string literals under 2,000 characters.")
    if isinstance(_hook_node, (ast.List, ast.Tuple, ast.Set)) and len(_hook_node.elts) > 1000:
        raise ValueError("Keep literal collections under 1,000 items.")
    if isinstance(_hook_node, ast.Dict) and len(_hook_node.keys) > 1000:
        raise ValueError("Keep literal dictionaries under 1,000 items.")
    if isinstance(_hook_node, ast.BinOp) and isinstance(_hook_node.op, ast.Mult):
        for _hook_side in (_hook_node.left, _hook_node.right):
            if isinstance(_hook_side, ast.Constant) and isinstance(_hook_side.value, int) and abs(_hook_side.value) > 10000:
                raise ValueError("Large repeated collections are disabled in the practice runner.")
        if isinstance(_hook_node.left, ast.Constant) and isinstance(_hook_node.right, ast.Constant):
            _hook_left = _hook_node.left.value
            _hook_right = _hook_node.right.value
            if isinstance(_hook_left, int) and isinstance(_hook_right, int) and abs(_hook_left * _hook_right) > 100000:
                raise ValueError("Large numeric products are disabled in the practice runner.")
            if isinstance(_hook_left, str) and isinstance(_hook_right, int) and len(_hook_left) * abs(_hook_right) > ${MAX_OUTPUT}:
                raise ValueError("Large repeated strings are disabled in the practice runner.")
            if isinstance(_hook_right, str) and isinstance(_hook_left, int) and len(_hook_right) * abs(_hook_left) > ${MAX_OUTPUT}:
                raise ValueError("Large repeated strings are disabled in the practice runner.")
    if isinstance(_hook_node, ast.BinOp) and isinstance(_hook_node.op, ast.Pow):
        raise ValueError("Exponentiation is disabled in this short practice runner.")

def _hook_range(*args):
    result = range(*args)
    if len(result) > 10000:
        raise ValueError("Keep range() loops to 10,000 iterations or fewer.")
    return result

_hook_safe_builtins = {
    "print": print, "range": _hook_range, "len": len, "str": str, "int": int,
    "float": float, "bool": bool, "list": list, "dict": dict, "set": set,
    "tuple": tuple, "enumerate": enumerate, "zip": zip, "sum": sum,
    "min": min, "max": max, "abs": abs, "round": round,
    "sorted": sorted, "reversed": reversed,
}
class _HookCappedOutput:
    def __init__(self):
        self.parts = []
        self.size = 0
        self.truncated = False
    def write(self, text):
        remaining = ${MAX_OUTPUT} - self.size
        if remaining > 0:
            self.parts.append(text[:remaining])
            self.size += min(len(text), remaining)
        if len(text) > remaining:
            self.truncated = True
        return len(text)
    def flush(self):
        pass
    def getvalue(self):
        value = "".join(self.parts)
        return value + ("\\n[output clipped]" if self.truncated else "")

_hook_output = _HookCappedOutput()
with redirect_stdout(_hook_output):
    exec(compile(_hook_tree, "<practice>", "exec"), {"__builtins__": _hook_safe_builtins})
_hook_output.getvalue()
`);
    pyodide.globals.delete("__hookcode_source");
    self.postMessage({ id, output: String(output ?? "") });
  } catch (error) {
    self.postMessage({ id, error: String(error?.message || error).slice(0, MAX_OUTPUT) });
  }
};
