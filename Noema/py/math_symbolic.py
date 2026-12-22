"""Opt-in local SymPy worker. Reads and writes one typed JSON object per line."""
import argparse
import json
import os
from pathlib import Path
import re
import sys
import tempfile

import blake3
import sympy as sp


SCHEMA = 1
FUNCTIONS = {k:getattr(sp,k) for k in ("sin","cos","tan","exp","sqrt","log")}
FUNCTIONS["ln"] = sp.log


def symbol(name):
    if not isinstance(name,str) or not re.fullmatch(r"[^\W\d]\w{0,63}",name):
        raise ValueError("invalid symbol name")
    return sp.Symbol(name, real=True)


def decode(node, budget):
    budget[0] -= 1
    if budget[0] < 0 or not isinstance(node,list) or not node:
        raise ValueError("invalid or oversized expression tree")
    op, *args = node
    if op == "number" and len(args)==1:
        n = args[0]
        if type(n) not in (float,int) or abs(n)>1e15:
            raise ValueError("invalid numeric literal")
        return sp.Rational(str(n))
    if op == "symbol" and len(args)==1:
        return symbol(args[0])
    if op in FUNCTIONS and len(args)==1:
        return FUNCTIONS[op](decode(args[0],budget))
    if op in ("+","-","*","/","^") and len(args)==2:
        a,b = (decode(x,budget) for x in args)
        if op == "+": return a+b
        if op == "-": return a-b
        if op == "*": return a*b
        if op == "/": return a/b
        if b.is_number and abs(b)>128:
            raise ValueError("power exceeds symbolic extension's bound")
        return a**b
    raise ValueError("unsupported expression node")


def encode(expr):
    if isinstance(expr,sp.Symbol):
        return ["symbol",str(expr)]
    if isinstance(expr,sp.Integer):
        n=int(expr)
        if abs(n)>2**53: raise ValueError("coefficient outside scalar precision")
        return ["number",n]
    if isinstance(expr,sp.Rational):
        return ["/",encode(expr.p),encode(expr.q)] if isinstance(expr.p,sp.Integer) else ["/",["number",int(expr.p)],["number",int(expr.q)]]
    if expr.is_Add or expr.is_Mul:
        iterator=iter(expr.args)
        v=encode(next(iterator))
        for item in iterator:
            v=["+" if expr.is_Add else "*",v,encode(item)]
        return v
    if expr.is_Pow: return ["^",encode(expr.base),encode(expr.exp)]
    f = str(expr.func)
    if len(expr.args)==1 and f in FUNCTIONS: return [f,encode(expr.args[0])]
    raise ValueError("result exceeds the elementary Noema expression language")


def process(request,cache):
    if not isinstance(request,dict) or set(request)!={"op","expression","variable"}:
        raise ValueError("expected op, expression and variable fields")
    var=symbol(request["variable"])
    op=request["op"]
    if op not in ("factor","integral"): raise ValueError("unsupported operation")
    inp=decode(request["expression"],[250])
    material=json.dumps([SCHEMA,sp.__version__,request],sort_keys=True,separators=(",",":"),allow_nan=False)
    digest=blake3.blake3(material.encode()).hexdigest()
    path=cache/(digest+".json")
    if path.exists():
        content=json.loads(path.read_text())
        if content.get("key")!=digest or "result" not in content:
            raise ValueError("invalid cache record")
        result=content["result"]
        decode(result,[4000])
        return {"cache_key":digest,"hit":True,"result":result}
    output=sp.factor(inp) if op=="factor" else sp.integrate(inp,var)
    if output.has(sp.Integral): raise ValueError("integral has no supported elementary result")
    result=encode(output)
    cache.mkdir(parents=True,exist_ok=True)
    with tempfile.NamedTemporaryFile("w",dir=cache,delete=False) as f:
        json.dump({"key":digest,"result":result},f,separators=(",",":"),allow_nan=False)
        f.flush()
        os.fsync(f.fileno())
    os.replace(f.name,path)
    return {"cache_key":digest,"hit":False,"result":result}


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--cache",type=Path,default=Path(os.environ.get("NOEMA_SYMPY_CACHE",Path.home()/".cache/noema/sympy")))
    args=p.parse_args()
    for line in sys.stdin:
        try:
            response=process(json.loads(line),args.cache)
        except (ValueError,TypeError,KeyError,ArithmeticError,OSError,RecursionError) as e:
            response={"error":str(e)}
        print(json.dumps(response,separators=(",",":"),allow_nan=False),flush=True)

if __name__=="__main__":
    main()
