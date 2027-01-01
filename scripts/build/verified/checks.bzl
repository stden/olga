"""Prove the functions Cargo uses. Only Rattle reads the generated contracts."""

load("@rattle//bazel:rules.bzl", "rattle_binary")

def rattle_check(name, src, ensures, smoke, deps = []):
    """Attach exactly one postcondition to each named public function."""
    out = name + ".rt"
    # Exclude only diagnostic and serialization attributes from the shared types.
    edits = [
        r"-e '/^#\[derive(/s/, Debug, serde::Serialize, serde::Deserialize)/)/'",
        r"-e '/^#\[derive(/s/, Debug, serde::Serialize)/)/'",
        r"-e '/^#\[derive(/s/, Debug)/)/'",
        r"-e '/^ *#\[serde(rename.*)\]$$/d' -e '/^ *#\[serde(skip)\]$$/d'",
    ]
    checks = ["test \"$$(grep -c '^pub fn ' $@)\" -eq %d" % len(ensures)]
    for fn, clause in ensures.items():
        edits.append("-e '/^pub fn %s(/s@ {$$@ ensures { %s } {@'" % (fn, clause.replace("&", "\\&")))
        checks.append("test \"$$(grep -c '^pub fn %s(.* ensures {' $@)\" -eq 1" % fn)
    native.genrule(
        name = "with_contracts",
        srcs = [src],
        outs = [out],
        cmd = "\n".join([
            "echo '#![total]' > $@",
            "sed %s $< >> $@" % " ".join(edits),
        ] + checks + [
            "echo 'fn main() { let _ = %s; }' >> $@" % smoke,
        ]),
    )
    rattle_binary(
        name = name,
        deps = deps,
        root = out,
        srcs = [out],
        visibility = ["//:__pkg__"],
    )
