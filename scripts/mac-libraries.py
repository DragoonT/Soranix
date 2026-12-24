#!/usr/bin/env python3
"""Makes a Mac app independent of Homebrew.

usage: mac-libraries.py App.app/Contents <library folder of Homebrew> [more libraries...]

Copies every library that the programs and plugins in the app need, and the ones these need in
turn, to Contents/Frameworks, and lets all of them look there. Whatever comes with macOS stays
where it is. Changing a file ends its signature, so each is signed again (without an account).
"""
import os
import re
import shutil
import subprocess
import sys

MACH = {b"\xcf\xfa\xed\xfe", b"\xca\xfe\xba\xbe"}


def run(*command):
    return subprocess.run(command, check=True, stdout=subprocess.PIPE, text=True).stdout


def is_program(path):
    if os.path.islink(path) or not os.path.isfile(path):
        return False
    with open(path, "rb") as f:
        return f.read(4) in MACH


def needs(path):
    """What a file needs: (name, whether it can do without). A library names itself first."""
    own = run("otool", "-D", path).splitlines()[1:]
    found = []
    for line in run("otool", "-L", path).splitlines()[1:]:
        m = re.match(r"\s+(.+?) \((.*)\)$", line)
        if m and m[1] not in own:
            found.append((m[1], m[2].endswith("weak")))
    return found


def rpaths(path):
    return re.findall(r"cmd LC_RPATH\n.*\n\s+path (.+) \(offset \d+\)", run("otool", "-l", path))


def of_the_system(name):
    return name.startswith(("/usr/lib/", "/System/"))


def find(name, origin, libraries):
    """The file that a name means, for the file that was at `origin`."""
    here = os.path.dirname(origin)
    if name.startswith("@rpath/"):
        rest = name[len("@rpath/"):]
        places = [p.replace("@loader_path", here) for p in rpaths(origin)]
        tries = [os.path.join(p, rest) for p in [*places, here, libraries]]
    elif name.startswith("@loader_path/"):
        tries = [os.path.join(here, name[len("@loader_path/"):])]
    else:
        tries = [name]
    tries.append(os.path.join(libraries, os.path.basename(name)))
    return next((os.path.realpath(t) for t in tries if os.path.isfile(t)), None)


def main(contents, libraries, *more):
    contents = os.path.realpath(contents)
    frameworks = os.path.join(contents, "Frameworks")
    os.makedirs(frameworks, exist_ok=True)
    places = {}  # where a library came from -> its copy
    todo = []  # (copy, where it came from)

    def bring(source, name):
        source = os.path.realpath(source)
        if source not in places:
            copy = os.path.join(frameworks, os.path.basename(name))
            if os.path.exists(copy):
                sys.exit(f"two different libraries are called {os.path.basename(name)}: {source}")
            shutil.copy(source, copy)
            os.chmod(copy, 0o755)
            places[source] = copy
            todo.append((copy, source))
        return places[source]

    for folder, _, names in os.walk(contents):
        if folder == frameworks:
            continue
        for path in (os.path.join(folder, n) for n in names):
            if is_program(path):
                # (the plugins were copied: what they need is found from where they were)
                was = os.path.join(libraries, "gstreamer-1.0", os.path.basename(path))
                todo.append((path, os.path.realpath(was) if os.path.isfile(was) else path))
    for library in more:
        bring(library, library)

    done = []
    while todo:
        path, origin = todo.pop()
        done.append(path)
        os.chmod(path, 0o755)
        change = []
        for name, optional in needs(path):
            if of_the_system(name):
                continue
            source = find(name, origin, libraries)
            if source is None:
                if optional:
                    continue
                sys.exit(f"{path} needs {name}, and it is not there")
            way = os.path.relpath(bring(source, name), os.path.dirname(path))
            change += ["-change", name, f"@loader_path/{way}"]
        for old in dict.fromkeys(rpaths(path)):
            change += ["-delete_rpath", old]
        # (for what is opened by its name alone, like libsoup by GStreamer)
        way = os.path.relpath(frameworks, os.path.dirname(path))
        change += ["-add_rpath", "@loader_path" if way == "." else f"@loader_path/{way}"]
        if os.path.dirname(path) == frameworks:
            change += ["-id", f"@rpath/{os.path.basename(path)}"]
        run("install_name_tool", *change, path)
        run("codesign", "--force", "--sign", "-", path)

    for path in done:
        for name, optional in needs(path):
            if not optional and not name.startswith("@") and not of_the_system(name):
                sys.exit(f"{path} still needs {name}")
    print(f"{len(done)} files, {len(places)} of them libraries")


if __name__ == "__main__":
    if len(sys.argv) < 3:
        sys.exit(__doc__)
    main(*sys.argv[1:])
