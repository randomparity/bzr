rhbz_setup_logging() {
    local identity output errors
    for identity in root apache; do
        output="$COMPARE_EXCHANGE_DIR/rhbz-logging-$identity.stdout"
        errors="$COMPARE_EXCHANGE_DIR/rhbz-logging-$identity.stderr"
        # The runner supplies the runtime/container; the embedded Perl must stay literal.
        # shellcheck disable=SC2016,SC2154
        if ! "$runtime" exec --user "$identity" -w /var/www/html/bugzilla "$container" \
            perl -I. -MBugzilla -MBugzilla::Config -MLog::Log4perl -e '
                my $identity = shift;
                die "QA contact initialization failed\n" unless Bugzilla->params->{useqacontact};
                if ($identity eq "root") {
                    Bugzilla->params->{useqacontact} = 1;
                    Bugzilla::Config::write_params();
                }
                die "QA contact initialization failed\n" unless Bugzilla->params->{useqacontact};
                die "Logger is not initialized\n" unless Log::Log4perl->initialized;
                my $appender = Log::Log4perl::appender_by_name("LOGFILE");
                my $path = $appender->filename;
                die "Unexpected fixture log destination\n" unless $path eq "data/bz.log";
                my $before = -s $path;
                my $marker = "bzr-rhbz-fixture-logging-$identity-$$";
                Log::Log4perl::get_logger("")->info($marker);
                open my $fh, "<", $path or die "Read fixture log: $!\n";
                local $/;
                my $content = <$fh>;
                die "Logger did not append marker\n"
                    unless (-s $path) > $before && index($content, $marker) >= 0;
                print "fixture-logging-ok\n";
            ' "$identity" >"$output" 2>"$errors"; then
            cat "$errors" >&2
            return 1
        fi
        if [[ -s $errors || $(<"$output") != fixture-logging-ok ]]; then
            cat "$errors" >&2
            return 1
        fi
    done
}

test_begin "setup-logging" "RHBZ setup initializes logging and appends"
if rhbz_setup_logging; then
    test_pass
else
    test_fail "RHBZ configured logger or QA initialization failed"
    printf '%s\n' \
        'For an older cached RHBZ fixture, rebuild with the same BZR_FUNC_IMAGE selection:' \
        '  BZR_BZ_VERSION=rhbz make functional-build' >&2
fi

test_begin "extensions" "RHBZ extensions are advertised"
if curl -fsS "$BZ_URL/rest/extensions" | jq -e '.extensions | has("ExternalBugs") and has("SubComponents") and has("RedHat")' >/dev/null; then
    test_pass
else
    test_fail "RHBZ did not advertise ExternalBugs, SubComponents, and RedHat"
fi

rhbz_component_array_bug() {
    local sql_file="$COMPARE_EXCHANGE_DIR/rhbz-component-array.sql"

    printf '%s\n' \
        "INSERT INTO bugs (assigned_to, bug_severity, bug_status, creation_ts, delta_ts, short_desc, op_sys, priority, product_id, rep_platform, reporter, version, component_id, everconfirmed) SELECT 1, 'normal', 'NEW', NOW(), NOW(), 'RHBZ XML-RPC component array comparison', 'Linux', 'Normal', p.id, 'PC', 1, 'unspecified', c.id, 1 FROM products p JOIN components c ON c.product_id = p.id WHERE p.name = 'TestProduct' AND c.name = 'TestComponent' LIMIT 1;" \
        'SELECT LAST_INSERT_ID();' >"$sql_file"
    run_bugzilla_sql_file "$sql_file" | tail -n1
}

test_begin "xmlrpc-component-array" "RHBZ XML-RPC preserves component arrays"
rhbz_component_bug_id=$(rhbz_component_array_bug)
if [[ $rhbz_component_bug_id =~ ^[1-9][0-9]*$ ]] &&
    resource_bzr rhbz-component-array-rest rest REST bug view "$rhbz_component_bug_id" --fields id,component &&
    resource_bzr rhbz-component-array-xmlrpc xmlrpc XMLRPC bug view "$rhbz_component_bug_id" --fields id,component &&
    jq -e '.component == ["TestComponent"]' \
        "$COMPARE_EXCHANGE_DIR/rhbz-component-array-rest.bzr.stdout.json" >/dev/null &&
    jq -e '.component == ["TestComponent"]' \
        "$COMPARE_EXCHANGE_DIR/rhbz-component-array-xmlrpc.bzr.stdout.json" >/dev/null; then
    test_pass
else
    test_fail "RHBZ component array did not match between REST and XML-RPC"
fi

test_begin "version-array" "RHBZ bug version is readable through REST and XML-RPC"
if resource_bzr rhbz-version-rest rest REST bug view "$rhbz_component_bug_id" --fields id,version &&
    resource_bzr rhbz-version-xmlrpc xmlrpc XMLRPC bug view "$rhbz_component_bug_id" --fields id,version &&
    jq -e '.version == ["unspecified"]' \
        "$COMPARE_EXCHANGE_DIR/rhbz-version-rest.bzr.stdout.json" >/dev/null &&
    jq -e '.version == ["unspecified"]' \
        "$COMPARE_EXCHANGE_DIR/rhbz-version-xmlrpc.bzr.stdout.json" >/dev/null; then
    test_pass
else
    test_fail "RHBZ version was not a one-element array through REST and XML-RPC"
fi
