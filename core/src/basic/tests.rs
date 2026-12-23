use super::*;
use crate::keyboard;

fn machine() -> Machine {
    let mut m = Machine::new();
    assert!(m.boot());
    m.disk = Some(crate::disk::Disk::blank(b"TEST"));
    m
}

/// Type at the keyboard as a person does, and wait until it is taken.
pub(super) fn type_in(m: &mut Machine, text: &str) {
    for c in text.chars() {
        let c = if c == '\n' { '\r' } else { c };
        assert!(m.press_char(c), "{c}");
        for _ in 0..200 {
            if m.keys_idle() {
                break;
            }
            m.frame();
        }
    }
}

/// Wait for READY or INPUT.
pub(super) fn settle(m: &mut Machine, frames: u32) {
    for _ in 0..frames {
        m.frame();
        if m.at_editor() && m.bus.ram[0xC6] == 0 {
            return;
        }
    }
    panic!("still busy: {}", screen(m));
}

pub(super) fn screen(m: &Machine) -> String {
    let page = (m.bus.ram[0x288] as usize) << 8;
    let row = |y: usize| -> String {
        (0..40)
            .map(|x| match m.bus.ram[page + y * 40 + x] & 0x7F {
                c @ 0..=31 => (c + 64) as char,
                c => c as char,
            })
            .collect::<String>()
            .trim_end()
            .to_string()
    };
    (0..25).map(row).collect::<Vec<_>>().join("\n")
}

/// Run a program and give what it prints, without the last READY.
fn run_with(m: &mut Machine, program: &str) -> String {
    m.launch_prg(&words::program(program)).unwrap();
    m.print(147);
    settle(m, 3000);
    screen(m).trim_end().trim_end_matches("READY").trim_end().to_string()
}

fn run(program: &str) -> String { run_with(&mut machine(), program) }

fn says(expression: &str) -> String { run(&format!("10 PRINT {expression}")).trim().to_string() }

#[test]
fn it_says_ready_and_does_what_is_typed() {
    let mut m = machine();
    assert!(screen(&m).trim_end().ends_with("READY"), "{}", screen(&m));
    type_in(&mut m, "print 2+3*4\n");
    settle(&mut m, 100);
    assert!(screen(&m).contains("PRINT 2+3*4\n 14\nREADY"), "{}", screen(&m));
    type_in(&mut m, "20 goto 10\n10 print \"hello \";\nlist\n");
    settle(&mut m, 100);
    assert!(screen(&m).contains("LIST\n10 PRINT \"HELLO \";\n20 GOTO 10\nREADY"), "{}", screen(&m));
    type_in(&mut m, "run\n");
    for _ in 0..100 {
        m.frame();
    }
    assert!(!m.at_editor() && screen(&m).contains("HELLO HELLO HELLO HELLO HELLO HELLO HELL"), "{}", screen(&m));
    m.press_char(keyboard::RUN_STOP_CHAR);
    settle(&mut m, 20);
    assert!(screen(&m).contains("STOPPED IN "), "{}", screen(&m));
    type_in(&mut m, "cont\n");
    for _ in 0..50 {
        m.frame();
    }
    assert!(!m.at_editor(), "{}", screen(&m));
    m.press_char(keyboard::RUN_STOP_CHAR);
    settle(&mut m, 20);
    type_in(&mut m, "new\n10 print 1\n");
    // The cursor goes up and the line is changed where it stands.
    type_in(&mut m, "\u{2191}\u{2192}\u{2192}\u{2192}\u{2192}\u{2192}\u{2192}\u{2192}\u{2192}\u{2192}2\nrun\n");
    settle(&mut m, 100);
    assert!(screen(&m).contains("10 PRINT 2\nRUN\n 2\nREADY"), "{}", screen(&m));
}

#[test]
fn numbers_and_operators() {
    for (e, v) in [
        ("1/3", ".333333333"), ("2^10", "1024"), ("-2^2", "-4"), ("2^-1", ".5"), ("(1+2)*3", "9"), ("10-3-2", "5"), ("2^3^2", "64"),
        ("1<2", "-1"), ("1>=2", "0"), ("3=3", "-1"), ("NOT 0", "-1"), ("NOT 5", "-6"), ("5 AND 3", "1"), ("5 OR 3", "7"), ("NOT 1=2", "-1"),
        ("1=1 AND 2=2", "-1"), ("2<>3", "-1"), ("-5+2", "-3"), ("3*-2", "-6"), (".1+.2", ".3"), ("1E3", "1000"), ("SGN(-7)", "-1"),
        ("INT(-1.5)", "-2"), ("ABS(-3)", "3"), ("SQR(16)", "4"), ("EXP(1)", "2.71828183"), ("LOG(10)", "2.30258509"), ("SIN(\u{3C0}/2)", "1"),
        ("COS(0)", "1"), ("TAN(\u{3C0}/4)", "1"), ("ATN(1)*4", "3.14159265"), ("LEN(\"ABC\")", "3"), ("VAL(\"12.5X\")", "12.5"),
        ("VAL(\" -3E2\")", "-300"), ("ASC(\"A\")", "65"), ("PEEK(1)", "55"), ("1 0 0", "100"), ("\"A\"<\"B\"", "-1"), ("\"AB\"=\"A\"+\"B\"", "-1"),
        ("LEFT$(\"HELLO\",2)+RIGHT$(\"HELLO\",2)", "HELO"), ("MID$(\"HELLO\",2,3)", "ELL"), ("MID$(\"HELLO\",4)", "LO"),
        ("STR$(5)+STR$(-5)", "5-5"), ("CHR$(72)+\"I\"", "HI"), ("99999999999", "1E+11"), ("7-7", "0"), ("X", "0"), ("X$+\"!\"", "!"),
        ("32768*2-1", "65535"), ("FRE(0)-65536*(FRE(0)<0)>38000", "-1"), ("4>3>2", "0"),
    ] {
        assert_eq!(says(e), v, "{e}");
    }
}

#[test]
fn loops_jumps_and_choices() {
    assert_eq!(run("10 FORI=1TO5:PRINTI;:NEXT"), " 1  2  3  4  5");
    assert_eq!(run("10 FORI=5TO1STEP-2:PRINTI;:NEXTI"), " 5  3  1");
    assert_eq!(run("10 FORI=1TO0:PRINTI:NEXT:PRINT\"END\";I"), " 1\nEND 2", "a loop is always done once");
    assert_eq!(run("10 FORA=1TO2:FORB=1TO2:PRINTA*10+B;:NEXTB,A"), " 11  12  21  22");
    assert_eq!(run("10 GOSUB100:PRINT\"B\":END\n100 PRINT\"A\":RETURN"), "A\nB");
    assert_eq!(run("10 X=X+1:IFX<4THEN10\n20 PRINTX"), " 4");
    assert_eq!(run("10 IF1=2THENPRINT\"NO\":PRINT\"NO\"\n20 IF\"A\"THENPRINT\"YES\":PRINT\"BOTH\""), "YES\nBOTH");
    assert_eq!(run("10 FORI=1TO4:ONIGOSUB100,200,300:NEXT:END\n100 PRINT1:RETURN\n200 PRINT2:RETURN\n300 PRINT3:RETURN"), " 1\n 2\n 3");
    assert_eq!(run("10 GO TO 30\n20 PRINT\"SKIPPED\"\n30 PRINT\"OK\":REM :PRINT\"NO\""), "OK");
    // Leaving loops by GOTO doesn't fill the stack, and RETURN ends the loops within.
    assert_eq!(run("10 FORI=1TO500:GOSUB100:NEXT:PRINT\"DONE\":END\n100 FORJ=1TO5:RETURN"), "DONE");
    assert_eq!(run("10 N=N+1:FORI=1TO9:IFN<200THEN10\n20 PRINTN"), " 200");
}

#[test]
fn variables_arrays_and_texts() {
    assert_eq!(run("10 COUNT=5:CO=6:PRINTCOUNT:A%=3.9:PRINTA%:A$=\"T\":A=1:PRINTA$;A;A%"), " 6\n 3\nT 1  3");
    assert_eq!(run("10 DIMA(3,4),B$(20):A(3,4)=7:A(0,0)=1:B$(20)=\"Z\":PRINTA(3,4);A(0,0);A(1,1);B$(20)"), " 7  1  0 Z");
    assert_eq!(run("10 A(10)=1:PRINTA(10)\n20 PRINTA(11)"), " 1\n\n?OUTSIDE THE ARRAY IN 20".replace("\n\n", "\n"));
    assert_eq!(run("10 READA,B$,C$:PRINTA;B$;C$:RESTORE:READD:PRINTD\n20 DATA 5, HELLO ,\"A,B:C\""), " 5 HELLO A,B:C\n 5");
    assert_eq!(run("10 DEFFNA(X)=X*X+Y:Y=1:X=9:PRINTFNA(3);X;FNA(FNA(1))"), " 10  9  5");
    // Texts that are no longer needed make room for new ones.
    let r = run("10 DIMK$(50):FORI=0TO50:K$(I)=STR$(I):NEXT\n20 FORI=1TO1500:A$=\"\":FORJ=1TO3:A$=A$+\"0123456789\":NEXT:NEXT\n30 S=0:FORI=0TO50:S=S+VAL(K$(I)):NEXT:PRINTS;A$");
    assert_eq!(r, " 1275 012345678901234567890123456789");
    assert_eq!(run("10 TI$=\"123456\":PRINTTI$;INT(TI/216000)"), "123456 12");
}

#[test]
fn what_goes_wrong_is_said_with_the_line() {
    for (p, t) in [
        ("10 PRONT 1", "?CAN'T READ THAT IN 10"), ("5 NEXT", "?NEXT WITHOUT ITS FOR IN 5"), ("7 RETURN", "?RETURN WITHOUT ITS GOSUB IN 7"),
        ("10 READA", "?NO DATA LEFT IN 10"), ("10 POKE1,256", "?NUMBER OUT OF RANGE IN 10"), ("10 A=1E38*10", "?NUMBER TOO LARGE IN 10"),
        ("10 DIMA(9999)", "?MEMORY IS FULL IN 10"), ("10 GOTO20", "?NO SUCH LINE IN 10"), ("10 A=1/0", "?DIVIDED BY ZERO IN 10"),
        ("10 A=\"X\"", "?TEXT AND NUMBERS MIXED UP IN 10"), ("10 GOSUB10", "?MEMORY IS FULL IN 10"), ("10 PRINTFNX(1)", "?NO SUCH FUNCTION IN 10"),
        ("10 DIMA(1),A(2)", "?ARRAY IS THERE ALREADY IN 10"), ("10 A$=\"0123456789\"\n20 A$=A$+A$:GOTO20", "?TEXT TOO LONG IN 20"),
        ("10 READA\n20 DATA X", "?NOT A NUMBER IN 20"), ("10 PRINT((((((((((((((((((((((((((1))))))))))))))))))))))))))", "?TOO MANY BRACKETS IN 10"),
        ("10 LOAD\"NONE\",8", "?FILE ISN'T THERE IN 10"), ("10 OPEN1,4", "?NOTHING IS CONNECTED THERE IN 10"), ("10 STOP", "STOPPED IN 10"),
        ("10 A=SQR(-1)", "?NUMBER OUT OF RANGE IN 10"), ("10 DEFFNA(X)=FNA(X):A=FNA(1)", "?TOO MANY BRACKETS IN 10"),
    ] {
        let mut m = machine();
        assert_eq!(run_with(&mut m, p), t, "{p}");
        let advice = m.advice().unwrap();
        assert!(advice.starts_with("Line ") && advice.ends_with('.'), "{advice}");
        type_in(&mut m, "print 1\n");
        settle(&mut m, 60);
        assert_eq!(m.advice(), None);
    }
}

#[test]
fn input_waits_for_an_answer_and_can_be_corrected() {
    let mut m = machine();
    let p = "10 INPUT\"NAME\";N$\n20 INPUTA,B\n30 PRINT\"HELLO \";N$;A+B\n40 INPUTB:PRINTB";
    m.launch_prg(&words::program(p)).unwrap();
    m.print(147);
    settle(&mut m, 200);
    type_in(&mut m, "andaa\u{8} b\n");
    settle(&mut m, 200);
    type_in(&mut m, "x\n");
    settle(&mut m, 200);
    assert!(screen(&m).contains("A NUMBER, PLEASE"), "{}", screen(&m));
    type_in(&mut m, "3\n");
    settle(&mut m, 200);
    type_in(&mut m, "4,5\n");
    settle(&mut m, 200);
    type_in(&mut m, "\n"); // nothing: it stays
    settle(&mut m, 200);
    let s = screen(&m);
    assert_eq!(s.trim_end(), "NAME? ANDA B\n? X\nA NUMBER, PLEASE\n? 3\nAND? 4,5\nTHE REST WASN'T NEEDED\nHELLO ANDA B 7\n?\n 4\nREADY");
}

#[test]
fn get_reads_keys_while_the_program_runs() {
    let mut m = machine();
    m.launch_prg(&words::program("10 GETA$:IFA$=\"\"THEN10\n20 PRINTASC(A$):IFA$<>\"Q\"THEN10")).unwrap();
    m.print(147);
    for c in ['a', '1', '\r', 'q'] {
        m.press_char(c);
        (0..12).for_each(|_| m.frame());
    }
    settle(&mut m, 100);
    assert_eq!(screen(&m).trim_end(), " 65\n 49\n 13\n 81\nREADY");
}

#[test]
fn programs_are_saved_loaded_and_files_written_and_read() {
    let mut m = machine();
    type_in(&mut m, "10 print\"kept\"\nsave\"one\",8\nnew\nlist\nload\"one\",8\nrun\n");
    settle(&mut m, 400);
    assert!(screen(&m).trim_end().ends_with("LOADING\nREADY\nRUN\nKEPT\nREADY"), "{}", screen(&m));
    type_in(&mut m, "save\"one\",8\n");
    settle(&mut m, 400);
    assert!(screen(&m).contains("?FILE NAME IS TAKEN"), "{}", screen(&m));
    type_in(&mut m, "verify\"one\",8\nsave\"@:one\"\nload\"$\",8\nlist\n");
    settle(&mut m, 400);
    assert!(!screen(&m).contains("NOT THE SAME") && screen(&m).contains("\"ONE\"") , "{}", screen(&m));
    let p = "10 OPEN1,8,2,\"DATA,S,W\":PRINT#1,\"ANNA,5\":PRINT#1,42:CLOSE1\n20 OPEN2,8,2,\"DATA,S,R\":INPUT#2,A$,B,C:PRINTA$;B;C;ST:GET#2,X$:PRINTST:CLOSE2\n30 OPEN15,8,15:INPUT#15,E,E$:PRINTE;E$";
    let p = p.replace("42:CLOSE1", "42;CHR$(13);:CLOSE1");
    assert_eq!(run_with(&mut m, &p), "ANNA 5  42  64\n 66\n 0  OK".replace("0  OK", "0 OK"));
    // One program goes on with another, which keeps the variables.
    let mut m = machine();
    m.disk.as_mut().unwrap().write(b"TWO", &words::program("10 PRINT\"TWO\";A")).unwrap();
    assert_eq!(run_with(&mut m, "10 A=7:PRINT\"ONE WITH A LONGER LINE\":LOAD\"TWO\",8"), "ONE WITH A LONGER LINE\nTWO 7");
}

#[test]
fn machine_code_and_the_chips_are_within_reach() {
    // LDX #5, INC $D021,X... kept simple: A+1 in $FB, the carry given back.
    let p = "10 FORI=0TO7:READA:POKE49152+I,A:NEXT\n20 POKE780,41:SYS49152:PRINTPEEK(251);PEEK(780)\n30 POKE53280,2:PRINTPEEK(53280)AND15\n40 WAIT53265,128:PRINT\"BELOW\"\n50 DATA24,105,1,133,251,96,0,0";
    assert_eq!(run(p), " 42  42\n 2\nBELOW");
    // USR doubles its number by adding 1 to the exponent.
    assert_eq!(run("10 POKE49152,230:POKE49153,97:POKE49154,96:POKE785,0:POKE786,192:PRINTUSR(21)"), " 42");
    // A raster interrupt keeps its time while BASIC works.
    let code = "120,169,127,141,13,220,169,27,141,17,208,169,100,141,18,208,169,33,141,20,3,169,192,141,21,3,169,1,141,26,208,88,96,173,18,208,133,252,230,253,14,25,208,76,129,234";
    let (a, b) = code.split_at(87);
    let p = format!("10 FORI=0TO45:READA:POKE49152+I,A:NEXT:SYS49152\n20 FORI=1TO200:A=SIN(I)*I:NEXT:PRINTPEEK(252);PEEK(253)\n30 DATA{a}\n40 DATA{}", &b[1..]);
    let r = run(&p);
    let n: Vec<u32> = r.split_whitespace().filter_map(|n| n.parse().ok()).collect();
    assert!(n.len() == 2 && (100..=101).contains(&n[0]) && n[1] > 25, "{r}");
}

/// A routine that reads what follows its SYS, and one that reads with CHRGET.
#[test]
fn machine_code_can_read_more_after_sys() {
    // JSR $AEFD; JSR $AD8A; JSR $B7F7; STY $FB; STA $FC; JSR $AEFD; JSR $B79E; STX $FD; RTS
    let code = "32,253,174,32,138,173,32,247,183,132,251,133,252,32,253,174,32,158,183,134,253,96";
    let p = format!("10 FORI=0TO21:READA:POKE49152+I,A:NEXT\n20 SYS49152 , 1000+24 , X+7:PRINTPEEK(251)+256*PEEK(252);PEEK(253)\n30 SYS49152,1\n40 DATA{code}");
    assert_eq!(run(&p), " 1024  7\n?CAN'T READ THAT IN 30");
    // JSR $0073 twice; STA $FB; JSR $0073; RTS: the letters after SYS n:
    let p = "10 FORI=0TO11:READA:POKE49152+I,A:NEXT\n20 SYS49152XY:PRINTPEEK(251)\n30 DATA32,115,0,133,251,32,115,0,96,0,0,0";
    assert_eq!(run(p), " 89");
    // LDA #0; LDY #193; JSR $AB1E; LDA #1; LDX #44; JMP $BDCD
    let p = "10 FORI=0TO13:READA:POKE49152+I,A:NEXT:POKE49408,72:POKE49409,73:POKE49410,0\n20 SYS49152:PRINT\n30 DATA169,0,160,193,32,30,171,169,1,162,44,76,205,189";
    assert_eq!(run(p), "HI300");
}

#[test]
fn a_running_program_is_in_a_saved_place() {
    let mut m = machine();
    m.launch_prg(&words::program("10 DIMA$(5):A$(3)=\"KEPT\":FORI=1TO400:GOSUB20:NEXT:PRINTA$(3);S:END\n20 S=S+I:RETURN")).unwrap();
    m.print(147);
    (0..60).for_each(|_| m.frame());
    assert!(!m.at_editor());
    let state = m.save_state();
    let mut n = machine();
    n.load_state(&state).unwrap();
    settle(&mut n, 3000);
    assert_eq!(screen(&n).trim_end(), "KEPT 80200\nREADY");
}

/// About as fast as the real one: a thousand empty rounds take a second or so.
#[test]
fn it_keeps_the_pace_of_a_c64() {
    for (p, low, high) in [
        ("10 FORI=1TO1000:NEXT", 40, 110), ("10 FORI=1TO100:A=SIN(I):NEXT", 100, 220), ("10 FORI=1TO100:PRINT\"HELLO\":NEXT", 60, 300),
        ("10 FORI=1TO500:A=A+I*2:NEXT", 90, 260),
    ] {
        let mut m = machine();
        m.launch_prg(&words::program(p)).unwrap();
        let from = m.frames;
        settle(&mut m, 2000);
        let n = m.frames - from;
        assert!((low..=high).contains(&n), "{p}: {n} frames");
    }
}

#[test]
fn the_editor_has_lines_of_two_rows_and_shows_codes_in_quotes() {
    let mut m = machine();
    let long = "10 a$=\"abcdefghijklmnopqrstuvwxyz0123456789\":print len(a$)+1000\n";
    type_in(&mut m, long);
    type_in(&mut m, "run\n");
    settle(&mut m, 100);
    assert!(screen(&m).trim_end().ends_with("RUN\n 1036\nREADY"), "{}", screen(&m));
    // Cursor down within quotes is a letter, and does its work when printed.
    type_in(&mut m, "new\n10 print\"a\u{2193}b\"\nrun\n");
    settle(&mut m, 100);
    assert!(screen(&m).ends_with("RUN\nA\n B\nREADY") || screen(&m).contains("RUN\nA\n B\nREADY"), "{}", screen(&m));
    type_in(&mut m, "list\n");
    settle(&mut m, 100);
    assert!(screen(&m).contains("10 PRINT\"AQB\""), "{}", screen(&m));
}

#[test]
fn what_is_inside_says_that_it_waits() {
    let mut m = machine();
    assert!(crate::inside::report(&m, "BASIC", false).contains("\"next\":[{\"at\":\"E5CD\",\"text\":\"READY, waiting for a line\"}]"));
    m.launch_prg(&words::program("10 A=SIN(A):GOTO 10")).unwrap();
    m.frame();
    assert!(crate::inside::report(&m, "BASIC", false).contains("BASIC, the next statement"));
}

#[test]
fn the_cursor_blinks_while_it_waits_and_leaves_nothing_behind() {
    let mut m = machine();
    let at = 1024 + m.bus.ram[0xD6] as usize * 40;
    let mut seen = [0; 2];
    for _ in 0..200 {
        m.frame();
        seen[(m.bus.ram[at] >> 7) as usize] += 1;
    }
    assert!(seen[0] > 70 && seen[1] > 70, "{seen:?}");
    for wait in 0..30 {
        (0..wait).for_each(|_| m.frame());
        type_in(&mut m, "a\u{8}");
    }
    type_in(&mut m, "print 1\n");
    settle(&mut m, 60);
    m.cursor_off();
    assert!(m.bus.ram[1024..2024].iter().all(|&c| c < 128));
    // Nor in a program.
    m.launch_prg(&words::program("10 GOTO 10")).unwrap();
    (0..60).for_each(|_| m.frame());
    assert!(m.bus.ram[1024..2024].iter().all(|&c| c == 32));
}

/// Whatever is in memory or typed, it answers and never stops the app.
#[test]
fn nonsense_never_breaks_it() {
    let mut seed = 0x1234_5678u32;
    let mut dice = move || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed
    };
    for round in 0..400 {
        let mut m = machine();
        let mut file = vec![1, 8];
        for line in 0..4u16 {
            file.extend([0xFF, 0xFF]);
            file.extend((line * 10).to_le_bytes());
            for _ in 0..dice() % 40 {
                let c = if dice() % 3 == 0 { b"0123456789:;,()\"$%AB "[dice() as usize % 21] } else { 0x80 + (dice() % 0x4C) as u8 };
                file.push(c);
            }
            file.push(0);
        }
        file.extend([0, 0]);
        if round % 4 == 0 {
            // Damaged: pointers and all.
            for _ in 0..5 {
                let i = 2 + dice() as usize % (file.len() - 2);
                file[i] = dice() as u8;
            }
        }
        m.launch_prg(&file).ok();
        for i in 0..60 {
            m.frame();
            if i % 7 == 0 {
                m.press_char(['\r', '1', '"', 'a', ',', '`'][dice() as usize % 6]);
            }
            if i == 30 && round % 3 == 0 {
                // Something writes over the pointers.
                for _ in 0..4 {
                    m.bus.ram[0x2B + dice() as usize % 24] = dice() as u8;
                }
            }
        }
        type_in(&mut m, "\nlist\nrun\n");
        (0..40).for_each(|_| m.frame());
    }
}
