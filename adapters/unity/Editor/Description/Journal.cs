// SPDX-License-Identifier: MIT
using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Runtime.CompilerServices;
using System.Security.Cryptography;
using System.Text;

[assembly: InternalsVisibleTo("Kassets.Editor.Tests")]

namespace Kassets
{
    // What the files of the project were before an export touched them, so that one that is stopped is
    // put back (docs/unity.md). In Kassets/Recovery, beside Assets: a copy of each file that was there,
    // "<rank>.before", and the journal, one line of JSON for each thing said:
    //   {"kassets_recovery":1}                           the first line
    //   {"path":"Assets/a","before":STATE,"at":TIME}     the file is about to change for the first time
    //   {"path":"Assets/a","again":true,"at":TIME}       it is about to change once more
    //   {"path":"Assets/a","after":STATE,"at":TIME}      it was written
    //   {"done":true}                                    the export went to its end: nothing is to be put back
    // A STATE is "nothing", "folder", or the SHA-256 of the bytes. A TIME is in UTC, in ISO 8601. Each line
    // is on the disk before what it announces, so a line that is cut announces nothing that was done.
    public sealed class Journal : IDisposable
    {
        public const int Version = 1;
        public const string Folder = "Kassets/Recovery";
        const string Lines = Folder + "/journal", Ignore = Folder + "/.gitignore";
        const string Ignored = "*\n", BeforeEnd = ".before";
        static readonly string First = "{\"kassets_recovery\":" + Version + "}";
        const string Done = "{\"done\":true}";
        const string Nothing = "nothing", AFolder = "folder";
        const string WaysOut = "No export starts until this is settled: put the files back from Git and take " + Folder
            + " away, or take " + Folder + " away to keep what is there";
        const string Linked = Folder + " goes through a link: what is elsewhere is neither read nor written. Put a folder in the place of the link, then export again. A folder that OneDrive keeps elsewhere may be taken for one";
        // The time of a file says that the export wrote it from this long before the line of the file, since
        // some disks round their times, to this long after the last line of the journal.
        const double SecondsBefore = 2, SecondsAfter = 60;

        // Called after each write of the journal and of the recovery, with its kind: the tests stop there.
        internal static Action<string> Hook = null;
        // The tests set it.
        internal static Func<DateTime> Clock = () => DateTime.UtcNow;

        sealed class Entry
        {
            // Left is null until the file was written once.
            public string Path, Before, Left;
            public bool Open;
            // When it was last said that it was about to change.
            public DateTime At;
            // The name of its copy.
            public int Rank;
        }

        readonly string root;
        // The files that were recorded, and those of the step that is not ended.
        readonly HashSet<string> known = new HashSet<string>(StringComparer.Ordinal);
        readonly List<string> open = new List<string>();
        FileStream lines;

        // Root is the folder of the project. Nothing is made before the first write is announced.
        public Journal(string root) { this.root = root; }

        // The work, then its end. An error in it puts everything back, then is thrown again. What comes after
        // the last line, which says that all is there, puts nothing back.
        public void Run(Action work)
        {
            try
            {
                work();
                SayDone();
            }
            catch (Exception e)
            {
                Dispose();
                try
                {
                    Recover(root);
                }
                catch (Build.Error cannot)
                {
                    throw new Build.Error("the export was stopped by an error (" + e.Message + "), and not all of it could be put back: " + cannot.Message);
                }
                throw;
            }
            Close();
        }

        // The files that the next step makes, changes, moves or takes away, before it touches them. They
        // are put back from the last to the first: a .meta comes before its file, a folder before what it holds.
        public void Before(params string[] paths)
        {
            foreach (var path in paths)
            {
                var wrong = Wrong(root, path);
                if (wrong != null) throw new Build.Error("\"" + path + "\" " + wrong + ": it could not be put back if the export was stopped, and is not written");
                // Windows gives this mark to folders too, where it means nothing.
                if (File.Exists(At(root, path)) && (File.GetAttributes(At(root, path)) & FileAttributes.ReadOnly) != 0)
                    throw new Build.Error("\"" + path + "\" is read-only, and is not written. Make it writable, or check it out, then export again");
            }
            foreach (var path in paths)
            {
                if (known.Contains(path)) Append(path, "again", "true");
                else
                {
                    if (lines == null) Begin();
                    var full = At(root, path);
                    var before = Directory.Exists(full) ? AFolder : Nothing;
                    if (File.Exists(full))
                    {
                        var copy = At(root, Copy(known.Count + 1));
                        File.Copy(full, copy, true);
                        // A copy that is read-only could be neither flushed nor, on Windows, taken away.
                        File.SetAttributes(copy, File.GetAttributes(copy) & ~FileAttributes.ReadOnly);
                        Flush(copy);
                        Hook?.Invoke("copy");
                        // Of the copy: it is what will be put back.
                        before = State(copy);
                    }
                    Append(path, "before", "\"" + before + "\"");
                    known.Add(path);
                }
                open.Add(path);
            }
            if (paths.Length > 0) Sync();
        }

        // The step is done: what it left. It is flushed first: the journal may be taken away before the
        // disk has the bytes, and nothing would tell that a power cut lost them.
        public void After()
        {
            foreach (var path in open)
            {
                var full = At(root, path);
                if (File.Exists(full))
                {
                    try
                    {
                        Flush(full);
                    }
                    catch (Exception e) when (e is IOException || e is UnauthorizedAccessException)
                    {
                        throw new Build.Error("\"" + path + "\" was written, and cannot be put on the disk for good: " + e.Message + " Close what has it open, then export again");
                    }
                    Hook?.Invoke("flush");
                }
                Append(path, "after", "\"" + State(full) + "\"");
            }
            if (open.Count > 0) Sync();
            open.Clear();
        }

        // The export went to its end.
        internal void End()
        {
            SayDone();
            Close();
        }

        void SayDone()
        {
            if (lines == null) return;
            Write(Done);
            Sync();
            Hook?.Invoke("done");
        }

        // Its journal is taken away. Another program may hold it: the next recovery takes it away then.
        void Close()
        {
            if (lines == null) return;
            Dispose();
            try
            {
                Clear(root);
            }
            catch (Exception e) when (e is IOException || e is UnauthorizedAccessException) { }
        }

        // Closes the journal, which stays on the disk.
        public void Dispose()
        {
            lines?.Dispose();
            lines = null;
        }

        void Begin()
        {
            if (ThroughLink(root, Folder)) throw new Build.Error(Linked);
            Directory.CreateDirectory(At(root, Folder));
            // In one move: a text that is cut would be taken for that of somebody, which stays.
            if (!File.Exists(At(root, Ignore)))
            {
                File.WriteAllText(At(root, Copy(0)), Ignored);
                File.Move(At(root, Copy(0)), At(root, Ignore));
            }
            Hook?.Invoke("line");
            // Without a buffer: what the disk refused is not written again when the file is closed.
            lines = new FileStream(At(root, Lines), FileMode.CreateNew, FileAccess.Write, FileShare.Read, 1);
            Append(First);
        }

        void Append(string path, string what, string value)
        {
            var line = new StringBuilder("{\"path\":");
            Record.Quote(line, path);
            Append(line.Append(",\"").Append(what).Append("\":").Append(value)
                .Append(",\"at\":\"").Append(Clock().ToString("o", CultureInfo.InvariantCulture)).Append("\"}").ToString());
        }

        void Append(string line)
        {
            Write(line);
            Hook?.Invoke("line");
        }

        // The lines of one call are put on the disk at once, before anything that they announce is touched: a
        // flush is the slow part of a step.
        void Write(string line)
        {
            var bytes = Encoding.UTF8.GetBytes(line + "\n");
            lines.Write(bytes, 0, bytes.Length);
        }

        void Sync() => lines.Flush(true);

        // Puts back what an export that was stopped left, then takes the journal away. The files that are as
        // before again are given one after the other, also when the recovery stops in the middle. A file that is neither as before nor as the export left it is somebody's: it is
        // not touched, and the recovery stops there. Stopped in any way, it starts again from the same journal.
        public static void Recover(string root, ICollection<string> back = null)
        {
            if (!Directory.Exists(At(root, Folder))) return;
            if (ThroughLink(root, Folder)) throw new Build.Error(Linked);
            List<Entry> entries;
            DateTime last;
            bool isDone;
            try
            {
                entries = Read(root, out last, out isDone);
            }
            catch (Exception e) when (e is IOException || e is UnauthorizedAccessException)
            {
                throw new Build.Error("an export was stopped, and " + Lines + " cannot be read: " + e.Message + " " + WaysOut);
            }
            for (var i = isDone ? -1 : entries.Count - 1; i >= 0; i--)
            {
                string why;
                try
                {
                    why = PutBack(root, entries, entries[i], last);
                }
                catch (Exception e) when (e is IOException || e is UnauthorizedAccessException)
                {
                    why = "cannot be written: " + e.Message;
                }
                if (why == null)
                {
                    back?.Add(entries[i].Path);
                    continue;
                }
                var left = entries.Take(i).Where(e => IsLeft(root, e)).Select(e => e.Path).ToList();
                // Git may not have them: the copies are the only ones of what was not committed.
                var copies = entries.Take(i + 1).Where(e => IsLeft(root, e) && File.Exists(At(root, Copy(e.Rank)))).Select(e => Copy(e.Rank) + " is that of " + e.Path).ToList();
                throw new Build.Error("an export was stopped, and the project cannot be put back as it was. " + entries[i].Path + " " + why + "; it is not touched"
                    + (left.Count == 0 ? "" : ", and these are not put back yet: " + string.Join(", ", left)) + ". "
                    + (copies.Count == 0 ? "" : "The copies from before the export, of what Git may not have: " + string.Join(", ", copies) + ". ") + WaysOut);
            }
            try
            {
                Clear(root);
            }
            catch (Exception e) when (e is IOException || e is UnauthorizedAccessException)
            {
                throw new Build.Error((isDone ? "the last export went to its end" : "the project is as it was before the export that was stopped") + ", and " + Lines + " cannot be taken away: " + e.Message + " Take " + Folder + " away, then export again");
            }
        }

        // Whether an export was stopped and is not put back yet. Nothing is written to know it: the check
        // alone does not put it back. A journal that cannot be read is one.
        public static bool IsPending(string root)
        {
            if (!Directory.Exists(At(root, Folder))) return false;
            try
            {
                return Read(root, out _, out var isDone).Count > 0 && !isDone;
            }
            catch (Exception)
            {
                return true;
            }
        }

        // Whether a file is still to be put back: one that cannot be read may be.
        static bool IsLeft(string root, Entry entry)
        {
            try
            {
                var now = State(At(root, entry.Path));
                return now != entry.Before && now != AFolder;
            }
            catch (Exception e) when (e is IOException || e is UnauthorizedAccessException)
            {
                return true;
            }
        }

        // Null when the file is as it was before the export, or why it is not.
        static string PutBack(string root, List<Entry> entries, Entry entry, DateTime last)
        {
            const string changed = "was changed by something else since";
            var full = At(root, entry.Path);
            var now = State(full);
            if (now == entry.Before) return null;
            if (now != entry.Left && !(entry.Open && InTheMiddle(root, entries, entry, last, now)))
                return now == Nothing && State(At(root, Copy(entry.Rank))) == entry.Before
                    ? "is not there any more, and " + Copy(entry.Rank) + " is its copy from before the export, to move back by hand" : changed;
            if (now == AFolder)
            {
                var held = Directory.EnumerateFileSystemEntries(full).FirstOrDefault();
                if (entry.Before != Nothing || held != null) return "holds what the export did not put there" + (held == null ? "" : ", " + Path.GetFileName(held));
                Directory.Delete(full);
            }
            else if (entry.Before == Nothing) File.Delete(full);
            else if (entry.Before == AFolder) return changed;
            else
            {
                // The copy itself goes back, in one move: nothing is ever half written, and a disk that is
                // full has room for it.
                var copy = At(root, Copy(entry.Rank));
                if (State(copy) != entry.Before) return "cannot be put back, its copy in " + Folder + " is not there or was changed";
                if (now == Nothing) File.Move(copy, full);
                else File.Replace(copy, full, null);
            }
            Hook?.Invoke("back");
            return null;
        }

        // The export was stopped before it said what it left of this file: is what is there of its hand?
        // Only the time tells. It wrote the file between the line that announced it and a moment after the
        // last one; at any other time, somebody may have, and is asked. The times are those of the lines:
        // the one of the file of the journal is lost when the project is copied.
        static bool InTheMiddle(string root, List<Entry> entries, Entry entry, DateTime last, string now)
        {
            var full = At(root, entry.Path);
            if (now == AFolder) return true;
            // Nothing is lost by putting back a file that is not there, but for a folder that somebody took away.
            if (now == Nothing) return Directory.Exists(Path.GetDirectoryName(full));
            // Unity makes the .meta that a new file misses, at its start too: it goes with that file.
            if (entry.Before == Nothing && entries.Any(e => e.Before == Nothing && e.Path + ".meta" == entry.Path)) return true;
            var written = File.GetLastWriteTimeUtc(full);
            return (entry.At - written).TotalSeconds <= SecondsBefore && (written - last).TotalSeconds <= SecondsAfter;
        }

        // The journal goes first: without it, nothing is to be put back. Then only what the package made:
        // what somebody put in the folder stays, and the folder with it.
        static void Clear(string root)
        {
            var wasThere = File.Exists(At(root, Lines));
            File.Delete(At(root, Lines));
            if (wasThere) Hook?.Invoke("clear");
            try
            {
                var folder = At(root, Folder);
                foreach (var copy in Directory.GetFiles(folder).Where(IsCopy)) File.Delete(copy);
                if (File.Exists(At(root, Ignore)) && File.ReadAllText(At(root, Ignore)) == Ignored) File.Delete(At(root, Ignore));
                foreach (var made in new[] { folder, Path.GetDirectoryName(folder) })
                    if (!Directory.EnumerateFileSystemEntries(made).Any()) Directory.Delete(made);
            }
            // What is left of the copies is taken away by the next recovery.
            catch (IOException) { }
            catch (UnauthorizedAccessException) { }
            Hook?.Invoke("clear");
        }

        static string Copy(int rank) => Folder + "/" + rank + BeforeEnd;

        static bool IsCopy(string full)
        {
            var name = Path.GetFileName(full);
            return name.Length > BeforeEnd.Length && name.EndsWith(BeforeEnd, StringComparison.Ordinal)
                && name.Take(name.Length - BeforeEnd.Length).All(c => c >= '0' && c <= '9');
        }

        // The journal is read as a file from elsewhere: it says what is written over and taken away.
        // Last is the time of its last line, but for the one that says that the export is done.
        static List<Entry> Read(string root, out DateTime last, out bool isDone)
        {
            last = default;
            isDone = false;
            var entries = new List<Entry>();
            if (!File.Exists(At(root, Lines))) return entries;
            var bytes = File.ReadAllBytes(At(root, Lines));
            // After a power cut, a disk may have the end of what was written and not what comes before, which is
            // then full of zeros: nothing from there on was flushed, and nothing that it says was touched yet.
            var lost = Array.IndexOf(bytes, (byte)0);
            if (lost > 0) Array.Resize(ref bytes, lost);
            // What follows the last end of a line was cut.
            var whole = Array.LastIndexOf(bytes, (byte)'\n') + 1;
            if (whole == 0 && !First.StartsWith(Encoding.UTF8.GetString(bytes), StringComparison.Ordinal))
                throw new Build.Error(Lines + " is not what the package writes. It is left as it is. " + WaysOut);
            var texts = Encoding.UTF8.GetString(bytes, 0, whole).Split('\n');
            var byPath = new Dictionary<string, Entry>(StringComparer.Ordinal);
            var opened = 0;
            var closing = false;
            for (var i = 0; i < texts.Length - 1; i++)
            {
                Build.Error Bad(string what) => new Build.Error(Lines + ", line " + (i + 1) + ": " + what + ". It is left as it is. " + WaysOut);
                Dictionary<string, object> line = null;
                try
                {
                    line = Json.Parse(texts[i]) as Dictionary<string, object>;
                }
                catch (Json.Error) { }
                if (line == null) throw Bad("this is not what the package writes");
                if (i == 0)
                {
                    if (!(line.TryGetValue("kassets_recovery", out var v) && v is double version)) throw Bad("this is not what the package writes");
                    if (version != Version) throw Bad("version " + version.ToString(CultureInfo.InvariantCulture) + ", this package reads version " + Version + ". Update the package to put back the export that was stopped");
                    continue;
                }
                if (isDone) throw Bad("nothing comes after the end of an export");
                if (line.ContainsKey("done"))
                {
                    if (opened > 0) throw Bad("the export ends before the end of a step");
                    isDone = true;
                    continue;
                }
                if (!(line.TryGetValue("path", out var p) && p is string path)) throw Bad("this is not what the package writes");
                var wrong = Wrong(root, path);
                if (wrong != null) throw Bad("\"" + path + "\" " + wrong);
                if (!(line.TryGetValue("at", out var a) && a is string text
                    && DateTime.TryParseExact(text, "o", CultureInfo.InvariantCulture, DateTimeStyles.RoundtripKind, out var at) && at.Kind == DateTimeKind.Utc))
                    throw Bad("its time is not one that the package writes");
                last = at;
                byPath.TryGetValue(path, out var entry);
                if (line.TryGetValue("after", out var after))
                {
                    if (entry == null || !entry.Open || !IsState(after)) throw Bad("this is not what the package writes");
                    entry.Left = (string)after;
                    entry.Open = false;
                    opened--;
                    closing = true;
                    continue;
                }
                // Only the last step may have files whose end was not said.
                if (closing && opened > 0) throw Bad("a step begins before the end of another");
                closing = false;
                if (line.TryGetValue("before", out var before))
                {
                    if (entry != null || !IsState(before)) throw Bad("this is not what the package writes");
                    entry = new Entry { Path = path, Before = (string)before, Rank = entries.Count + 1 };
                    entries.Add(entry);
                    byPath[path] = entry;
                }
                else if (entry == null || entry.Open || !line.ContainsKey("again")) throw Bad("this is not what the package writes");
                entry.Open = true;
                entry.At = at;
                opened++;
            }
            return entries;
        }

        static bool IsState(object value) =>
            value is string s && (s == Nothing || s == AFolder || s.Length == 64 && s.All(c => c >= '0' && c <= '9' || c >= 'a' && c <= 'f'));

        // Why a path is not one that the recovery writes, or null.
        static string Wrong(string root, string path)
        {
            var steps = path.Split('/');
            // Windows passes over the points and the spaces that end a name: ".. " is a "..".
            if (steps.Length < 2 || steps[0] != "Assets" && steps[0] != "ProjectSettings" || steps.Any(s => s.Trim(' ', '.').Length == 0))
                return "is no path under Assets/ or ProjectSettings/";
            if (path.Any(c => char.IsControl(c) || c == '\\' || c == ':'))
                return "has a letter that is a name nowhere else: \\, : or one that no line shows";
            return ThroughLink(root, path) ? "goes through a link" : null;
        }

        static bool ThroughLink(string root, string path)
        {
            var at = root;
            foreach (var step in path.Split('/'))
            {
                at = Path.Combine(at, step);
                FileAttributes attributes;
                try
                {
                    // A link whose end is gone is there too, where File.Exists says that nothing is.
                    attributes = File.GetAttributes(at);
                }
                // Nothing is there, and nothing below it.
                catch (Exception e) when (e is FileNotFoundException || e is DirectoryNotFoundException)
                {
                    return false;
                }
                if ((attributes & FileAttributes.ReparsePoint) != 0) return true;
            }
            return false;
        }

        static string At(string root, string path) => Path.Combine(root, path);

        // Another program may read the file at this moment.
        static void Flush(string full)
        {
            using (var stream = new FileStream(full, FileMode.Open, FileAccess.ReadWrite, FileShare.ReadWrite | FileShare.Delete)) stream.Flush(true);
        }

        static string State(string full)
        {
            if (Directory.Exists(full)) return AFolder;
            if (!File.Exists(full)) return Nothing;
            using (var sha = SHA256.Create())
            using (var stream = File.OpenRead(full))
                return string.Concat(sha.ComputeHash(stream).Select(b => b.ToString("x2")));
        }
    }
}
