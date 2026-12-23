//! What can go wrong, in a few words on the C64's screen and in a sentence for
//! whoever wants to know.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trouble {
    Unreadable,
    NoFor,
    NoGosub,
    NoData,
    BadNumber,
    TooLarge,
    Full,
    NoLine,
    OutsideArray,
    ArrayExists,
    DividedByZero,
    OnlyInProgram,
    Mixed,
    TextTooLong,
    NotANumber,
    TooDeep,
    CantGoOn,
    NoFunction,
    NoFile,
    NoDevice,
    AlreadyOpen,
    NotOpen,
    TooManyFiles,
    NoName,
    FileExists,
    DiskTrouble,
    Different,
    /// Not trouble: RUN/STOP, or the word STOP.
    Stopped,
}

use Trouble::*;

impl Trouble {
    /// On the C64's screen, after a question mark.
    pub fn short(self) -> &'static str {
        match self {
            Unreadable => "CAN'T READ THAT",
            NoFor => "NEXT WITHOUT ITS FOR",
            NoGosub => "RETURN WITHOUT ITS GOSUB",
            NoData => "NO DATA LEFT",
            BadNumber => "NUMBER OUT OF RANGE",
            TooLarge => "NUMBER TOO LARGE",
            Full => "MEMORY IS FULL",
            NoLine => "NO SUCH LINE",
            OutsideArray => "OUTSIDE THE ARRAY",
            ArrayExists => "ARRAY IS THERE ALREADY",
            DividedByZero => "DIVIDED BY ZERO",
            OnlyInProgram => "ONLY WORKS IN A PROGRAM",
            Mixed => "TEXT AND NUMBERS MIXED UP",
            TextTooLong => "TEXT TOO LONG",
            NotANumber => "NOT A NUMBER",
            TooDeep => "TOO MANY BRACKETS",
            CantGoOn => "CAN'T GO ON",
            NoFunction => "NO SUCH FUNCTION",
            NoFile => "FILE ISN'T THERE",
            NoDevice => "NOTHING IS CONNECTED THERE",
            AlreadyOpen => "FILE IS OPEN ALREADY",
            NotOpen => "FILE ISN'T OPEN",
            TooManyFiles => "TOO MANY FILES OPEN",
            NoName => "FILE NEEDS A NAME",
            FileExists => "FILE NAME IS TAKEN",
            DiskTrouble => "DISK DOESN'T TAKE IT",
            Different => "NOT THE SAME",
            Stopped => "STOPPED",
        }
    }

    /// Under the picture: what it means and what to do.
    pub fn advice(self) -> &'static str {
        match self {
            Unreadable => "Something here isn't BASIC. Look for a misspelt word, a missing bracket or quote, or a missing colon between two statements.",
            NoFor => "NEXT goes back to a FOR, and none is running. Check that the FOR comes first and that the two name the same variable.",
            NoGosub => "RETURN goes back to a GOSUB, and none is running. Put END before your subroutines, so that the program doesn't run into them.",
            NoData => "READ found nothing more to read. Add to the DATA, or start it over with RESTORE.",
            BadNumber => "This number is too large, too small or negative where it is used. POKE takes 0 to 255, for example, and whole numbers go up to 32767.",
            TooLarge => "The result is over 1.7E+38, the largest number there is.",
            Full => "The program, its variables or its loops need more memory than there is. A GOSUB that never gets to RETURN does this too.",
            NoLine => "GOTO, GOSUB or RUN names a line that isn't in the program. LIST shows which there are.",
            OutsideArray => "The number in brackets is larger than DIM allows. Without DIM, an array goes from 0 to 10.",
            ArrayExists => "DIM can be used once for each array, and before the array is used. CLR forgets them all.",
            DividedByZero => "Nothing can be divided by zero. Test for it with IF first.",
            OnlyInProgram => "INPUT, GET, READ from a file and DEF need a line number in front of them. Then type RUN.",
            Mixed => "Text goes in variables with a $ and in quotes, numbers in those without. STR$ and VAL turn one into the other.",
            TextTooLong => "A text can have up to 255 characters.",
            NotANumber => "Something was read that isn't a number. Read it into a variable with a $, or look at the DATA.",
            TooDeep => "Work out part of it first and put that in a variable.",
            CantGoOn => "CONT works after STOP or RUN/STOP, as long as the program hasn't been changed. Start it with RUN.",
            NoFunction => "Define it with DEF FN before it is used.",
            NoFile => "LOAD \"$\",8 and then LIST shows what is on the disk. It replaces the program in memory.",
            NoDevice => "The disk drive is number 8 and the screen 3. There is no printer.",
            AlreadyOpen => "CLOSE the file first, or use another number for it.",
            NotOpen => "OPEN it first, with the same number.",
            TooManyFiles => "Ten files can be open at once. CLOSE one.",
            NoName => "Put a name in quotes after it, like SAVE \"HELLO\",8.",
            FileExists => "Pick another name, or put @: in front of it to replace the old one: SAVE \"@:HELLO\",8.",
            DiskTrouble => "The disk is full, can't be written to, or is damaged there.",
            Different => "The program in memory isn't the one on the disk.",
            Stopped => "CONT goes on from here, LIST shows the program, RUN starts it again.",
        }
    }
}
