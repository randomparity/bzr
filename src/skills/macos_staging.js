// Read the destination ACL using macOS JavaScript for Automation and libSystem.
// The standalone installers embed this same program so a raw download can run it.
function run(argv) {
    ObjC.bindFunction("chdir", ["int", ["string"]]);
    ObjC.bindFunction("__error", ["int *", []]);
    ObjC.bindFunction("geteuid", ["unsigned int", []]);
    ObjC.bindFunction("acl_get_file", ["void *", ["string", "int"]]);
    ObjC.bindFunction("acl_to_text", ["void *", ["void *", "long *"]]);
    ObjC.bindFunction("acl_free", ["int", ["void *"]]);

    if ($.chdir(argv[0]) !== 0) throw Error("cannot enter destination");
    const errno = $.__error();
    const nil = $.NSValue.valueWithPointer(null);
    const acl = $.acl_get_file(".", 0x100); // ACL_TYPE_EXTENDED
    const readError = errno[0];
    if ($.NSValue.valueWithPointer(acl).isEqualToValue(nil)) {
        // Darwin returns ENOENT for an existing directory without an extended ACL.
        if (readError === 2) return;
        throw Error("cannot read destination ACL (errno " + readError + ")");
    }
    try {
        const length = Ref();
        const text = $.acl_to_text(acl, length);
        if ($.NSValue.valueWithPointer(text).isEqualToValue(nil)) throw Error("cannot read ACL entries");
        try {
            const bytes = $.NSData.dataWithBytesLength(text, length[0]);
            const entries = ObjC.unwrap($.NSString.alloc.initWithDataEncoding(bytes, 4)).trim().split("\n");
            checkEntries(entries, String($.geteuid()));
        } finally {
            $.acl_free(text);
        }
    } finally {
        $.acl_free(acl);
    }
}

function checkEntries(entries, owner) {
    if (entries.shift() !== "!#acl 1") throw Error("unrecognized ACL format");
    for (const line of entries) {
        const fields = line.split(":");
        const rights = fields.pop();
        const flags = fields.pop().split(",");
        if (flags[0] !== "allow" && flags[0] !== "deny") throw Error("unrecognized ACL entry");
        const inheritable = flags.includes("file_inherit") || flags.includes("directory_inherit");
        const own = fields[0] === "user" && fields[fields.length - 1] === owner;
        if (rights && flags[0] === "allow" && inheritable && !own) {
            throw Error("an inheritable ACL grants access to another principal");
        }
    }
}
