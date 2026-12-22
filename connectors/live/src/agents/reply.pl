# SPDX-License-Identifier: GPL-3.0-or-later
# Hands one message of the person to a session, through the program that runs it.
#
# After __END__ come the way and the session, then its folder, then the message.
# It says "go" just before the message can arrive, and "ok" or "no" with a reason at the end.
# "go" alone: nobody knows whether it arrived.
use strict;
use warnings;
use File::Glob 'bsd_glob';
use File::Temp 'tempfile';
use JSON::PP;
use POSIX ':sys_wait_h';

$| = 1;
$SIG{PIPE} = 'IGNORE';
$SIG{ALRM} = sub { exit };
alarm 24;
my ($way, $id) = split ' ', <DATA>;
chomp(my $dir = <DATA>);
my $text = do { local $/; <DATA> };

sub no_ { print "no $_[0]\n"; exit }
sub ok_ { print "ok\n"; exit }

# Runs a program to its end with $in as its input. Its answer goes to files: what it may leave
# running would hold a pipe open.
sub run {
    my ($in, @command) = @_;
    my ($out, $err) = (scalar tempfile(), scalar tempfile());
    pipe my $from, my $to or no_('program');
    my $pid = fork // no_('program');
    if (!$pid) {
        open STDIN,  '<&', $from;
        open STDOUT, '>&', $out;
        open STDERR, '>&', $err;
        close $to;
        { exec { $command[0] } @command }
        POSIX::_exit(127);
    }
    close $from;
    print $to $in;
    close $to;
    waitpid $pid, 0;
    my $status = $?;
    seek $_, 0, 0 for $out, $err;
    local $/;
    return ($status, <$out> // '', <$err> // '');
}

# The words of a text, however it was wrapped.
sub words { join ' ', split ' ', $_[0] }

# T3 Code keeps which thread has each session. Its own command delivers, or queues while the
# agent works.
sub t3 {
    my $sql = <<"SQL";
with s as (
  select thread_id, json_extract(payload_json, '\$.nativeThreadRef.nativeId') as id,
         coalesce(last_run_ordinal, -1) as run, updated_at as at
  from orchestration_v2_projection_provider_threads)
select thread_id from s where id = '$id' and not exists (
  select 1 from s n where n.thread_id = s.thread_id and n.id <> s.id and (n.run, n.at) > (s.run, s.at))
limit 1
SQL
    my $store = "$ENV{HOME}/.t3/userdata/statev2.sqlite";
    my ($status, $thread) = run('', 'sqlite3', '-readonly', $store, $sql);
    no_('t3') if $status;
    chomp $thread;
    # The thread went on with another session, or T3 Code no longer has it.
    no_('moved') if $thread !~ /^\w[\w:.-]*$/;
    print "go\n";
    ($status) = run($text, 't3', 'thread', 'send', '--json', $thread, '-');
    $status ? no_('t3') : ok_();
}

sub claude {
    # It takes these as its own commands.
    no_('command') if $text =~ m{^[/!]};
    chdir $dir or no_('folder');
    my (undef, $list) = run('', 'claude', 'agents', '--json', '--all');
    my $all = eval { decode_json($list) };
    no_('program') if ref $all ne 'ARRAY';
    my @known = grep { ($_->{sessionId} // '') eq $id } @$all;
    my ($live) = grep { ($_->{status} // $_->{state} // '') =~ /^(?:idle|busy|working|waiting|blocked)$/ } @known;
    if ($live) {
        # Only one program may write in a session.
        no_('open') if ($live->{kind} // '') ne 'background' || $^O ne 'darwin';
        no_('asks') if ($live->{status} // $live->{state}) =~ /^(?:waiting|blocked)$/;
        return enter();
    }
    # It goes on in the background and in its folder. Once there, it keeps its settings.
    my $back = grep { ($_->{kind} // '') eq 'background' } @known;
    my @here = $back ? () : ('--settings', '{"worktree":{"bgIsolation":"none"}}');
    print "go\n";
    my ($status, @said) = run('', 'claude', '--resume', $id, '--bg', @here, '--', $text);
    my $said = "@said";
    my ($job) = $said =~ /backgrounded\W+([0-9a-f]{4,})/;
    if ($said =~ /started a copy/) {
        # Someone opened it just now. The copy is ours: it goes away.
        run('', 'claude', $_, $job) for $job ? ('stop', 'rm') : ();
        no_('open');
    }
    no_('untrusted') if $said =~ /not trusted/i;
    no_('program') if $status;
    $job ? ok_() : exit;
}

# A session in the background takes a message from a terminal that enters it. The file of the
# session tells when it has it.
sub enter {
    my $home = $ENV{HOME};
    $home =~ s/([\\\[\]{}*?~ ])/\\$1/g;
    my ($file) = bsd_glob("$home/.claude/projects/*/$id.jsonl") or no_('program');
    my $end = -s $file;
    pipe my $from, my $to or no_('program');
    print "go\n";
    my $pid = fork // no_('program');
    if (!$pid) {
        setpgrp;
        open STDIN,  '<&', $from;
        open STDOUT, '>', '/dev/null';
        open STDERR, '>', '/dev/null';
        close $to;
        { exec 'script', '-q', '/dev/null', 'claude', '--resume', $id, '--', $text }
        POSIX::_exit(127);
    }
    my ($there, $gone);
    for (1 .. 75) {
        select undef, undef, undef, 0.2;
        $gone = waitpid($pid, WNOHANG) == $pid;
        last if ($there = has($file, $end)) || $gone;
    }
    if (!$gone) {
        kill 'TERM', -$pid;
        waitpid $pid, 0;
    }
    $there ? ok_() : exit;
}
sub has {
    my ($file, $end) = @_;
    my $sent = $text;
    utf8::decode($sent);
    open my $lines, '<', $file or return;
    seek $lines, $end, 0;
    while (my $line = <$lines>) {
        next if $line !~ /"type":\s*"(?:user|queue-operation)"/;
        my $it = eval { decode_json($line) } or next;
        my $said = $it->{message} ? $it->{message}{content} : $it->{content};
        $said = join "\n", map { $_->{text} // () } @$said if ref $said eq 'ARRAY';
        return 1 if defined $said && words($said) eq words($sent);
    }
    return;
}

# The daemon of Codex is what goes on with a session nobody has open. It queues while it works.
sub codex {
    run('', 'codex', 'app-server', 'daemon', 'start');
    print "go\n";
    my ($status) = run('', 'codex', 'queue', '--thread', $id, "--message=$text", '--resume');
    $status ? no_('program') : ok_();
}

my %ways = (t3 => \&t3, claude => \&claude, codex => \&codex);
$ways{$way}->();
__END__
