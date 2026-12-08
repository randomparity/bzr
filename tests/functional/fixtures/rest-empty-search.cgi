#!/usr/bin/perl
use strict;
use warnings;

# Hybrid search fallback fixture (issue #1017): REST `Bug.search` answers an
# empty list, so bzr retries over XML-RPC; every other REST call and the
# XML-RPC endpoint redirect to the live Bugzilla, which applies the real
# search, permissions and sort.
my $path = $ENV{PATH_INFO} // '';
if ($path eq '/rest/bug') {
    print "Content-Type: application/json\r\n\r\n";
    print '{"bugs":[]}';
    exit 0;
}
if ($path =~ m{^(/rest/[A-Za-z_/]+|/xmlrpc\.cgi)$}) {
    my $target = $1;
    my $query = $ENV{QUERY_STRING} // '';
    $target .= "?$query" if length $query;
    print "Status: 307 Temporary Redirect\r\n";
    print "Location: $target\r\n\r\n";
    exit 0;
}
print "Status: 404 Not Found\r\n";
print "Content-Type: application/json\r\n\r\n";
print '{"error":true,"message":"unknown fixture endpoint"}';
