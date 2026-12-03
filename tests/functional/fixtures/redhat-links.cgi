#!/usr/bin/perl
use strict;
use warnings;

my $path = $ENV{PATH_INFO} // '';
# Inject an extension crash while leaving search data and permissions to Bugzilla.
if ($path =~ m{^/fallback/rest/bug/\d+$}) {
    print "Status: 500 Internal Server Error\r\n";
    print "Content-Type: application/json\r\n\r\n";
    print '{"error":true,"code":100500,"message":"Extension crash fixture"}';
    exit 0;
}
if ($path =~ m{^/fallback(/rest/(?:bug|version|whoami|valid_login|user))$}) {
    my $target = $1;
    my $query = $ENV{QUERY_STRING} // '';
    print "Status: 307 Temporary Redirect\r\n";
    print "Location: $target?$query\r\n\r\n";
    exit 0;
}
print "Content-Type: application/json\r\n\r\n";
if ($path eq '/rest/version' || $path eq '/fallback/rest/version') {
    print '{"version":"5.0.0"}';
    exit 0;
}

my %bugs = (
    998 => '{"id":998,"summary":"Red Hat duplicate root","status":"CLOSED",'
        . '"duplicates":[{"bug_id":1117050,"summary":"vendor object"}]}',
    1117050 => '{"id":1117050,"summary":"Red Hat duplicate child","status":"CLOSED",'
        . '"duplicates":[{"bug_id":1200000}]}',
    1200000 => '{"id":1200000,"summary":"Red Hat duplicate leaf","status":"CLOSED",'
        . '"duplicates":[]}',
);

# `bug links` reads its root id on the direct endpoint, which faults on a bug
# the caller cannot see, and batches the related ids through the search
# endpoint below, where an omission is skippable (issue #719).
if ($path =~ m{^/rest/bug/(\d+)$}) {
    my $id = $1;
    if (exists $bugs{$id}) {
        print '{"bugs":[' . $bugs{$id} . ']}';
    }
    else {
        print '{"error":true,"code":101,"message":"Bug #' . $id . ' does not exist."}';
    }
    exit 0;
}

if ($path ne '/rest/bug') {
    print '{"error":true,"message":"unknown fixture endpoint"}';
    exit 0;
}

my %requested = map { $_ => 1 }
    (($ENV{QUERY_STRING} // '') =~ /(?:^|&)id=(\d+)/g);
my @matches = map { $bugs{$_} } grep { $requested{$_} } sort { $a <=> $b } keys %bugs;
print '{"bugs":[' . join(',', @matches) . ']}';
