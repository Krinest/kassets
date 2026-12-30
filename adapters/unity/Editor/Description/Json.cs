// SPDX-License-Identifier: MIT
using System;
using System.Collections.Generic;
using System.Globalization;
using System.Text;

namespace Kassets
{
    // A small reader of its own: JsonUtility is a class of Unity, which this half does without, and
    // neither System.Text.Json nor Newtonsoft is sure to be in an editor. A value is a
    // Dictionary<string, object>, a List<object>, a string, a double, a bool, or null.
    public static class Json
    {
        public const int MaxDepth = 64;

        public sealed class Error : Exception
        {
            public Error(string message) : base(message) { }
        }

        public static object Parse(string text)
        {
            var reader = new Reader(text);
            reader.Space();
            var value = reader.Value(0);
            reader.Space();
            if (!reader.End) throw reader.Fail("nothing was expected after the value");
            return value;
        }

        sealed class Reader
        {
            readonly string text;
            int at;

            public Reader(string text) { this.text = text ?? ""; }

            public bool End => at >= text.Length;

            public Error Fail(string what)
            {
                int line = 1, column = 1;
                for (var i = 0; i < at && i < text.Length; i++)
                {
                    if (text[i] == '\n') { line++; column = 1; }
                    else column++;
                }
                return new Error("line " + line + ", column " + column + ": " + what);
            }

            public void Space()
            {
                while (at < text.Length && (text[at] == ' ' || text[at] == '\t' || text[at] == '\n' || text[at] == '\r')) at++;
            }

            public object Value(int depth)
            {
                if (depth > MaxDepth) throw Fail("the values are nested more than " + MaxDepth + " deep");
                if (End) throw Fail("a value was expected, the file ends");
                var c = text[at];
                if (c == '{') return Object(depth);
                if (c == '[') return Array(depth);
                if (c == '"') return String();
                if (c == '-' || (c >= '0' && c <= '9')) return Number();
                if (Word("true")) return true;
                if (Word("false")) return false;
                if (Word("null")) return null;
                throw Fail("a value was expected");
            }

            bool Word(string word)
            {
                if (string.CompareOrdinal(text, at, word, 0, word.Length) != 0) return false;
                at += word.Length;
                return true;
            }

            Dictionary<string, object> Object(int depth)
            {
                var result = new Dictionary<string, object>(StringComparer.Ordinal);
                at++;
                Space();
                if (!End && text[at] == '}') { at++; return result; }
                while (true)
                {
                    Space();
                    if (End || text[at] != '"') throw Fail("a name between quotes was expected");
                    var name = String();
                    if (result.ContainsKey(name)) throw Fail("\"" + name + "\" is given twice");
                    Space();
                    if (End || text[at] != ':') throw Fail("a : was expected");
                    at++;
                    Space();
                    result[name] = Value(depth + 1);
                    Space();
                    if (End) throw Fail("a , or a } was expected, the file ends");
                    if (text[at] == ',') { at++; continue; }
                    if (text[at] == '}') { at++; return result; }
                    throw Fail("a , or a } was expected");
                }
            }

            List<object> Array(int depth)
            {
                var result = new List<object>();
                at++;
                Space();
                if (!End && text[at] == ']') { at++; return result; }
                while (true)
                {
                    Space();
                    result.Add(Value(depth + 1));
                    Space();
                    if (End) throw Fail("a , or a ] was expected, the file ends");
                    if (text[at] == ',') { at++; continue; }
                    if (text[at] == ']') { at++; return result; }
                    throw Fail("a , or a ] was expected");
                }
            }

            string String()
            {
                at++;
                var sb = new StringBuilder();
                while (true)
                {
                    if (End) throw Fail("a text is not closed");
                    var c = text[at++];
                    if (c == '"') return Whole(sb.ToString());
                    if (c < 0x20) throw Fail("a text holds a control character");
                    if (c != '\\') { sb.Append(c); continue; }
                    if (End) throw Fail("a text is not closed");
                    var e = text[at++];
                    switch (e)
                    {
                        case '"': sb.Append('"'); break;
                        case '\\': sb.Append('\\'); break;
                        case '/': sb.Append('/'); break;
                        case 'b': sb.Append('\b'); break;
                        case 'f': sb.Append('\f'); break;
                        case 'n': sb.Append('\n'); break;
                        case 'r': sb.Append('\r'); break;
                        case 't': sb.Append('\t'); break;
                        case 'u':
                            if (at + 4 > text.Length) throw Fail("a \\u needs four digits");
                            if (!int.TryParse(text.Substring(at, 4), NumberStyles.AllowHexSpecifier, CultureInfo.InvariantCulture, out var code))
                                throw Fail("a \\u needs four digits");
                            at += 4;
                            sb.Append((char)code);
                            break;
                        default: throw Fail("\\" + e + " means nothing in a text");
                    }
                }
            }

            // Half of a letter in two halves is lost in bytes: two ids that differ by it would be one.
            string Whole(string text)
            {
                for (var i = 0; i < text.Length; i++)
                {
                    if (!char.IsSurrogate(text[i])) continue;
                    if (i + 1 >= text.Length || !char.IsSurrogatePair(text[i], text[i + 1])) throw Fail("a text holds half a letter");
                    i++;
                }
                return text;
            }

            double Number()
            {
                var start = at;
                if (text[at] == '-') at++;
                if (End || text[at] < '0' || text[at] > '9') throw Fail("a digit was expected");
                if (text[at] == '0') at++;
                else while (!End && text[at] >= '0' && text[at] <= '9') at++;
                if (!End && text[at] == '.')
                {
                    at++;
                    if (End || text[at] < '0' || text[at] > '9') throw Fail("a digit was expected after the point");
                    while (!End && text[at] >= '0' && text[at] <= '9') at++;
                }
                if (!End && (text[at] == 'e' || text[at] == 'E'))
                {
                    at++;
                    if (!End && (text[at] == '+' || text[at] == '-')) at++;
                    if (End || text[at] < '0' || text[at] > '9') throw Fail("a digit was expected in the exponent");
                    while (!End && text[at] >= '0' && text[at] <= '9') at++;
                }
                var value = double.Parse(text.Substring(start, at - start), NumberStyles.Float, CultureInfo.InvariantCulture);
                if (double.IsInfinity(value) || double.IsNaN(value))
                {
                    at = start;
                    throw Fail("a number is too large");
                }
                return value;
            }
        }
    }
}
