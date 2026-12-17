// Read the destination ACL using macOS JavaScript for Automation and libSystem.
// The standalone installers embed this same program so a raw download can run it.
function run(argv) {
    ObjC.bindFunction("chdir", ["int", ["string"]]);
    ObjC.bindFunction("__error", ["int *", []]);
    ObjC.bindFunction("geteuid", ["unsigned int", []]);
    ObjC.bindFunction("acl_get_file", ["void *", ["string", "int"]]);
    ObjC.bindFunction("acl_to_text", ["void *", ["void *", "long *"]]);
    ObjC.bindFunction("acl_free", ["int", ["void *"]]);

    if ($.chdir(argv[0]) !== 0) throw new Error("cannot enter destination");
    const errno = $.__error();
    const nil = $.NSValue.valueWithPointer(null);
    checkVolumeOwnership(nil);
    const acl = $.acl_get_file(".", 0x100); // ACL_TYPE_EXTENDED
    const readError = errno[0];
    if ($.NSValue.valueWithPointer(acl).isEqualToValue(nil)) {
        // Darwin returns ENOENT for an existing directory without an extended ACL.
        if (readError === 2) return;
        throw new Error("cannot read destination ACL (errno " + readError + ")");
    }
    try {
        const length = Ref();
        const text = $.acl_to_text(acl, length);
        if ($.NSValue.valueWithPointer(text).isEqualToValue(nil)) throw new Error("cannot read ACL entries");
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

// Darwin's attrlist contains a bitmap count and five 32-bit attribute sets.
// ATTR_VOL_INFO | ATTR_VOL_MOUNTFLAGS returns the byte length and one flags word.
function checkVolumeOwnership(nil) {
    ObjC.bindFunction("calloc", ["unsigned int *", ["unsigned long", "unsigned long"]]);
    ObjC.bindFunction("free", ["void", ["void *"]]);
    ObjC.bindFunction("getattrlist", ["int", ["string", "void *", "void *", "unsigned long", "unsigned long"]]);
    const request = $.calloc(6, 4);
    const result = $.calloc(2, 4);
    try {
        if ($.NSValue.valueWithPointer(request).isEqualToValue(nil)
            || $.NSValue.valueWithPointer(result).isEqualToValue(nil)) {
            throw new Error("cannot reserve memory for the volume ownership check");
        }
        request[0] = 5; // ATTR_BIT_MAP_COUNT, followed by a zero reserved field
        request[2] = 0x80004000; // ATTR_VOL_INFO | ATTR_VOL_MOUNTFLAGS
        if ($.getattrlist(".", request, result, 8, 0) !== 0 || result[0] !== 8) {
            throw new Error("cannot read destination volume ownership flags; select an ownership-enabled volume");
        }
        if ((result[1] & 0x00200000) !== 0) { // MNT_IGNORE_OWNERSHIP
            throw new Error("destination volume ignores ownership; select an ownership-enabled volume");
        }
    } finally {
        $.free(result);
        $.free(request);
    }
}

function checkEntries(entries, owner) {
    const header = /^!#acl 1(?: (?:defer_inherit|no_inherit)(?:,(?:defer_inherit|no_inherit))?)?$/;
    if (!header.test(entries.shift())) throw new Error("unrecognized ACL format");
    const modifying = new Set(["write", "append", "delete", "delete_child", "writeattr",
        "writeextattr", "writesecurity", "chown", "add_file", "add_subdirectory"]);
    const readonly = new Set(["read", "execute", "readattr", "readextattr", "readsecurity",
        "list", "search", "synchronize"]);
    for (const line of entries) {
        const fields = line.split(":");
        // acl_to_text omits the final colon for a native ACE with no rights.
        const emptyRights = fields.length === 5 && /^(?:user|group)$/.test(fields[0])
            && /^\d+$/.test(fields[3]) && /^(?:allow|deny)(?:,|$)/.test(fields[4]);
        const rights = emptyRights ? [] : fields.pop().split(",").filter(Boolean);
        if (rights.some(right => !modifying.has(right) && !readonly.has(right))) {
            throw new Error("unrecognized ACL right");
        }
        const flags = fields.pop().split(",");
        if (flags[0] !== "allow" && flags[0] !== "deny") throw new Error("unrecognized ACL entry");
        const inheritable = flags.includes("file_inherit") || flags.includes("directory_inherit");
        const own = fields[0] === "user" && fields[fields.length - 1] === owner;
        const permitsModification = rights.some(right => modifying.has(right));
        if (permitsModification && flags[0] === "allow" && inheritable && !own) {
            throw new Error("an inheritable ACL grants access to another principal; " +
                "use a private destination or adjust its inheritable ACL");
        }
    }
}
