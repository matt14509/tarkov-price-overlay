let sink = () => { };
export function setStatSink(fn) {
    sink = fn;
}
/** 하루 요약 키에 n 을 더한다(키는 짧게, 영문 소문자 2~4자). */
export function stat(key, n = 1) {
    try {
        sink(key, n);
    }
    catch { }
}
