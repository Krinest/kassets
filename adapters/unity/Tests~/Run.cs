// SPDX-License-Identifier: MIT
using System;
using System.Linq;
using System.Reflection;

namespace Kassets.Tests
{
    // Every public static method of this assembly whose name is a scenario is one test, run in turn:
    // no package to fetch. An argument runs those whose name holds it.
    public static class Run
    {
        public static int Main(string[] args)
        {
            var tests = typeof(Run).Assembly.GetTypes().Where(t => t != typeof(Run) && t.Namespace == "Kassets.Tests")
                .SelectMany(t => t.GetMethods(BindingFlags.Public | BindingFlags.Static))
                .Where(m => m.GetParameters().Length == 0 && m.ReturnType == typeof(void) && m.Name.All(c => char.IsLower(c) || c == '_' || char.IsDigit(c)))
                .Where(m => args.Length == 0 || m.Name.Contains(args[0]))
                .OrderBy(m => m.DeclaringType.Name).ThenBy(m => m.Name).ToList();
            var failed = 0;
            foreach (var test in tests)
            {
                try
                {
                    test.Invoke(null, null);
                    Console.WriteLine("ok   " + test.Name);
                }
                catch (TargetInvocationException e)
                {
                    failed++;
                    Console.WriteLine("FAIL " + test.Name + ": " + e.InnerException);
                }
            }
            Console.WriteLine(tests.Count + " tests, " + failed + " failed");
            return failed == 0 && tests.Count > 0 ? 0 : 1;
        }
    }

    public static class Check
    {
        public static void That(bool condition, string what)
        {
            if (!condition) throw new Exception(what);
        }

        public static void Equal<T>(T expected, T got, string what)
        {
            if (!Equals(expected, got)) throw new Exception(what + ": expected " + expected + ", got " + got);
        }
    }
}
