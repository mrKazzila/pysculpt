"""Детерминированные исходники для parse-only эксперимента."""
def cases():
    params = ", ".join(f"p{i}: T = Depends(dep)" for i in range(90))
    items = ",\n".join(f"k{i}=v" for i in range(140))
    for name, text in {
        "signature": f"def f({params}): pass",
        "method": f"class C:\n def f(self, {params}): pass",
        "keywords": f"f({items})",
        "migration": "op.create_table('t'," + ",".join(f"Column('c{i}', Integer)" for i in range(90)) + ")",
        "dict": "d={" + ",".join(f"{i}: 0" for i in range(140)) + "}",
        "list": "v=[" + "0," * 140 + "]",
        "tuple": "v=(" + "0," * 140 + ")",
        "annotation": "v: tuple[" + "T," * 140 + "]",
        "mixed": "v=[" + ",".join("f(" * 12 + "0" + ")" * 12 for _ in range(90)) + "]",
    }.items():
        yield name, text
    for n in (31, 32, 33):
        for name, left, right in (("calls","f(",")"),("containers","[","]"),("parens","(",")")):
            yield f"{name}-{n}", left*n + "x" + right*n
        for name, line in (("indent","if x:"),("classes","class C:")):
            yield f"{name}-{n}", "\n".join(" "*i + line for i in range(n)) + "\n" + " "*n + "pass"
    for n in (255, 256, 257):
        yield f"unary-{n}", "-"*(n-1) + "x"
    for n in (100, 140):
        for name,text in (("bin","x"+"+x"*n),("attr","x"+".a"*n),("sub","x"+"[0]"*n),("union","v: T"+"|T"*n)):
            yield f"{name}-{n}", text
