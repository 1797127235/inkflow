// Exercise the portable frontend ABI with the pinned MSIME library and disposable data.
#include "input.h"
#include <cassert>
#include <filesystem>
#include <fstream>
#include <iostream>
#include <string>
#include <string_view>

using namespace std::string_view_literals;
namespace fs = std::filesystem;

struct Replay {
    InkRuntime *runtime;
    InkSession *session;
    InkFrame frame{};
    Replay(const char *resources, const char *settings, const char *profile)
        : runtime(ink_runtime_new(resources, settings, profile)),
          session(ink_session_new(runtime)) {
        assert(runtime && session);
    }
    Replay(const Replay &) = delete;
    ~Replay() {
        ink_session_free(session);
        ink_runtime_free(runtime);
    }
    void key(uint32_t code, uint32_t row = 0) {
        auto rc = ink_key(session, code, 0, frame.token, row, &frame);
        assert(rc == 0 && frame.count <= frame.page_size && frame.page_size <= 9);
        assert(frame.caret <= frame.focus_end &&
               frame.focus_end <= std::string_view(frame.display).size());
    }
    void type(std::string_view raw) {
        for (unsigned char c : raw)
            key(c);
    }
    void first(std::string_view word) { assert(frame.count && frame.words[0] == word); }
    void commit(uint32_t code, std::string_view text, uint32_t row = 0) {
        key(code, row);
        if (frame.commit != text)
            std::cerr << "Expected " << text << ", got " << frame.commit << "\n";
        assert(frame.handled && frame.commit == text && !*frame.raw && frame.count == 0);
    }
};

int main(int argc, char **argv) {
    assert(argc == 4);
    const auto settings = fs::path(argv[2]) / "input.conf";
    fs::create_directories(settings.parent_path());
    {
        std::ofstream(settings) << "output_script=traditional\n";
        Replay r(argv[1], argv[2], argv[3]);
        r.type("shurufa");
        r.first("輸入法");
        r.commit(INK_PICK, "輸入法");
        r.type("wozaixuexiAI");
        r.first("我在學習 AI");
        r.commit('1', "我在學習 AI");
        r.type("github");
        r.commit(' ', "GitHub");
        r.key(INK_UNICODE);
        r.type("+6c49");
        r.commit(' ', "汉");
        r.type("zhongguo");
        r.first("中國");
        r.key(INK_NEXT);
        r.key(INK_PREV);
        r.first("中國");
        std::ofstream(settings) << "output_script=simplified\n";
        r.commit(' ', "中國");
        r.type("zhongguo");
        r.commit(' ', "中国");
        fs::remove(settings);
    }
    {
        Replay r(argv[1], argv[2], argv[3]);
        auto &f = r.frame;
        // With no custom phrases, the pinned dictionary decides order and spelling.
        r.type("srf");
        assert(f.count >= 2 && f.words[1] == "输入法"sv);
        const std::string native_srf = f.words[0];
        r.commit('2', "输入法");
        for (auto [code, text] : {std::pair{"shuruf", "输入法"}, {"wsm", "为什么"},
                                  {"xi'an", "西安"}, {"vscode", "VSCode"},
                                  {"wozaixuexiAI", "我在学习 AI"}}) {
            r.type(code);
            r.first(text);
            r.commit(' ', text);
        }
        for (auto [code, text] : {std::pair{"nihap", "你好"}, {"mingtianjiudian","明天九点"},
                {"bangwoxiegedockerfile","帮我写个 dockerfile"},
                {"wozaishiyonglinux","我在使用 Linux"}}) {
            r.type(code);
            r.first(text);
            r.commit(' ', text);
        }
        r.type("nihao");
        r.key(INK_SYLLABLE_LEFT);
        assert(f.caret == 2);
        r.key(INK_SYLLABLE_RIGHT);
        r.key(INK_READING);
        assert(std::string_view(f.display).find("你好") != std::string_view::npos);
        r.commit(' ', "你好");
        r.type("ni");
        r.key(INK_EXPAND);
        assert(f.count == 9 && f.page_size == 9);
        auto extra = std::string(f.words[8]);
        r.commit('9', extra);
        r.type("niho");
        assert(f.page_size==5);
        r.key(INK_CARET,3);
        r.type("a");
        r.commit(' ', "你好");
        r.key(INK_EXPRESSION);
        r.type("2*(3+4)");
        r.commit(' ', "14");
        r.key(INK_EXPRESSION);
        r.type("123");
        r.key(INK_DOWN);
        r.key(INK_DOWN);
        r.commit(' ', "壹佰贰拾叁元整");
        r.key(INK_UNICODE);
        r.type("+4e2d");
        r.commit(' ', "中");
        r.key(INK_SYMBOL);
        r.type("alpha");
        r.commit(' ', "α");
        r.key(INK_CHAIZI);
        r.type("renmu");
        r.commit(' ', "休");
        r.key(INK_DATE);
        r.type("mingtian");
        assert(f.count > 0 && f.tool == INK_DATE);
        r.key(INK_ESC);
        r.type("beijign");
        r.first("北京");
        r.commit(' ', "北京");
        r.type("zaijain");
        r.commit(' ', "再见");
        r.type("zhongguorm");
        r.commit(INK_PICK, "中国人民", 0);
        r.type("nihaoshijie");
        r.key(INK_SYLLABLE_LEFT);
        r.key(INK_ERASE_SYLLABLE);
        assert(f.raw == "nihaojie"sv);
        r.type("shi");
        r.commit(INK_ENTER, "nihaoshijie");
        r.type("mingtianwanshangjiudian");
        r.commit(' ', "明天晚上九点");
        r.type("mingtianjiudianyike");
        r.commit(' ', "明天九点一刻");
        r.type("woyongGITHUB");
        r.commit(' ', "我用 GITHUB");
        r.type("jinx");
        r.first("jinx");
        assert(f.count >= 2 && f.words[1] == "进行"sv);
        r.commit('2', "进行");
        // A Chinese row may consume only a prefix. Match both the committed
        // text and the remaining composition against a click on the same row.
        for (auto code : {"python", "anzhuangpython"}) {
            r.type(code);
            assert(f.count >= 3);
            r.key(INK_PICK, 2);
            const std::string picked = f.commit, remaining = f.raw;
            assert(f.handled && !picked.empty());
            ink_clear(r.session);
            r.type(code);
            r.key('3');
            assert(f.handled && f.commit == picked && f.raw == remaining);
            ink_clear(r.session);
        }
        r.type("anzhuangpython");
        r.commit('0', "安装 python 0");
        r.type("niho"); ink_idle(r.session); r.key(INK_LEFT); r.type("a");
        r.first("你好"); r.commit(' ', "你好");
        std::ofstream(settings)<<"count=9\n";
        r.type("ni");
        assert(f.count==9);
        auto ninth=std::string(f.words[8]);
        r.commit('9',ninth);
        // A phrase sharing an English key must never rewrite an English segment.
        std::ofstream(settings)
            << "mixed=1\ninline=1\nvocabulary=github person@example.com|hello CUSTOM-HELLO"
               "|weekly {{year}} Report|python Py Thon|vscode VS Code\n"
               "scenes={\"off\":{\"settings\":{\"inline\":false},\"packs\":[]}}\n";
        ink_scene(r.session, "off");
        for (auto [code, text] : {std::pair{"github", "GitHub"}, {"woyonggithub", "我用 GitHub"},
                                  {"hello", "hello"}, {"weekly", "weekly"}, {"python", "Py Thon"}}) {
            r.type(code);
            r.first(text);
            r.commit(' ', text);
        }
        ink_scene(r.session, "");
        r.type("woyonggithub");
        r.first("我用 GitHub");
        r.commit(INK_PICK, "我用 GitHub");
        r.type("github");
        r.first("person@example.com");
        r.commit(' ', "person@example.com");
        r.type("vscode");
        r.commit(' ', "VS Code");
        std::ofstream(settings)
            << "vocabulary=srf 私人简拼|wjtxqcs 我今天想去超市|inkflow InkFlow|pytorch PyTorch|api API\n";
        for (auto [code, text] : {std::pair{"wjtxqcs", "我今天想去超市"}, {"inkflow", "InkFlow"},
                                  {"woyongpytorch", "我用 PyTorch"}, {"zhegeshiapi", "这个是 API"}}) {
            r.type(code);
            r.first(text);
            r.commit(' ', text);
        }
        r.type("srf");r.first("私人简拼");ink_clear(r.session);
        ink_private(r.session,1);
        r.type("srf");r.first(native_srf);ink_clear(r.session);
        ink_private(r.session,0);
        std::ofstream(settings)<<"";
        r.type("python");
        r.commit(INK_ENTER, "python");
        r.key('3');
        assert(!f.handled && !*f.raw);
        r.type("python");
        r.commit('0', "python0");
        r.type("python");
        assert(f.count == 5 && f.has_next);
        r.commit('6', "python6");
        r.type("python");
        r.key(INK_EXPAND);
        assert(f.count >= 6);
        auto sixth = std::string(f.words[5]);
        r.key('6');
        assert(f.handled && f.commit == sixth);
        ink_clear(r.session);
        r.type("firefox");
        assert(f.count < 3);
        r.commit('3', "firefox3");
        std::ofstream(settings) << "versions=0\n";
        r.type("python");
        r.key('0');
        assert(!f.handled && !*f.commit);
        ink_clear(r.session);
        std::ofstream(settings) << "";
        r.type("hello@example.com");
        assert(f.url && f.raw == "hello@example.com"sv);
        r.commit(' ', "hello@example.com");
        r.type("https://github.com/ink-flow?v=1");
        assert(f.url);
        r.commit(' ', "https://github.com/ink-flow?v=1");
        r.type("woyonggithub");
        r.first("我用 GitHub");
        r.commit(INK_PICK, "我用 GitHub");
        r.commit(',', "，");
        r.type("jintianxierustdaima");
        r.first("今天写 rust 代码");
        r.commit(INK_PICK, "今天写 rust 代码");
        r.type("firefoxliulanqi");
        r.commit(' ', "Firefox 浏览器");
        r.type("nihoa");
        r.first("你好");
        assert(f.display == "nihoa → ni'hao"sv);
        r.key(INK_EDIT_LEFT);
        r.first("你好");
        r.commit('1', "你好");
        r.type("nihoa");
        r.commit(INK_ENTER, "nihoa");
        r.type("shurfa");
        r.commit(' ', "输入法");
        r.type("woyonglinux");
        r.commit(' ', "我用 Linux");

        r.type("ni");
        assert(f.has_next && f.offset == 0);
        r.key(INK_UP);
        assert(f.offset == 0 && f.selected == 0);
        auto token = f.token;
        r.key(INK_NEXT);
        assert(f.offset == 5 && f.selected == 0);
        std::string secondPage = f.words[0];
        assert(ink_key(r.session, INK_NEXT, 0, token, 0, &f) == 5);
        assert(ink_key(r.session, INK_PICK, 0, token, 0, &f) == 5);
        r.key(INK_UP);
        assert(f.offset == 0 && f.selected == 4);
        r.key(INK_DOWN);
        assert(f.offset == 5 && f.selected == 0 && f.words[0] == secondPage);
        while (f.has_next) {
            auto offset = f.offset;
            r.key(INK_NEXT);
            assert(f.offset == offset + f.page_size && f.count);
        }
        auto last = f.offset, count = f.count;
        for (unsigned i = 0; i < count; ++i)
            r.key(INK_DOWN);
        r.key(INK_NEXT);
        assert(f.offset == last && f.selected == count - 1 && !f.has_next);
        while (f.offset > f.page_size) {
            auto offset = f.offset;
            r.key(INK_PREV);
            assert(f.offset + f.page_size == offset);
        }
        r.key(INK_PREV);
        assert(f.offset == 0);
        r.first("你");
        r.key(INK_DOWN);
        r.commit(' ', "泥");

        for (auto [keys, word] : {std::pair{"woyongpytorch", "我用 pytorch"},
                                  {"ninkanzheyanganpaikeyima", "您看这样安排可以吗"},
                                  {"nvzhujueyandetaihaole","女主角演得太好了"}}) {
            ink_clear(r.session);
            r.type(keys);
            r.first(word);
            r.commit(' ', word);
        }
        ink_clear(r.session);
        r.type("wojiaoxiaoming");
        r.key(INK_EDIT_LEFT);
        assert(f.display == "我叫小明"sv && f.caret == 9 && f.focus_end == 12);
        r.key(INK_PICK, 4);
        assert(f.display == "我叫小铭"sv);
        r.key(INK_HOME);
        assert(f.display == "我叫小铭"sv && f.caret == 0 && f.focus_end > 0);
        r.key(INK_END);
        assert(f.display == "我叫小铭"sv && f.caret == 9 && f.focus_end == 12);
        r.commit(INK_ENTER, "我叫小铭");
        r.type("womingtianzaoshangqugongsi");
        r.first("我明天早上去公司");
        r.commit(' ', "我明天早上去公司");
        ink_clear(r.session);
        for (auto [keys, word] : {std::pair{"zhongguoo", "中国"}, {"xiexiee", "谢谢"},
                                  {"shurufaa", "输入法"}}) {
            r.type(keys);
            assert(f.count >= 2 && f.words[1] == std::string_view(word));
            r.commit('2', word);
            ink_clear(r.session);
        }
        r.type("shurufaa");
        r.commit(' ', "输入法啊");
        ink_clear(r.session);
        ink_preceding(r.session, "明天上午");
        r.type("jiudian");
        r.first("九点");
        r.commit(' ', "九点");
        ink_clear(r.session);
        ink_preceding(r.session, "这家");
        r.type("jiudian");
        r.first("酒店");
        r.key(INK_ESC);
        ink_private(r.session, 1);
        ink_preceding(r.session, "明天上午");
        r.type("jiudian");
        r.first("酒店");
        ink_private(r.session, 0);
        // Ranking remains available when typo correction is off.
        std::ofstream(settings) << "correct=0\nneural=1\n";
        r.type("womingtianzaoshangqugongsi");
        r.first("我明天早上去公司");
        r.commit(' ', "我明天早上去公司");
        // The promoted sentence and displaced leader retain their original
        // engine indices for direct selection, even after filtering rows.
        ink_clear(r.session);
        r.type("womingtianzaoshangqugongsi");
        assert(f.count >= 2 && f.words[1] == "我命甜枣上去公司"sv);
        r.commit(INK_PICK, "我命甜枣上去公司", 1);
        ink_clear(r.session);
        std::ofstream(settings) << "scheme=xiaohe\nneural=1\n";
        r.type("womktmzcuhqugssi");
        r.first("我明天早上去公司");
        r.commit(INK_PICK, "我明天早上去公司");
        ink_clear(r.session);
        // This case deliberately starts from the unrescored lattice sentence.
        std::ofstream(settings) << "correct=0\nneural=0\n";
        r.type("womingtianzaoshangqugongsi");
        r.first("我命甜枣上去公司");
        r.key(INK_EDIT_LEFT);
        for (int i = 0; i < 6; ++i)
            r.key(INK_LEFT);
        r.type("331");
        r.commit(INK_ENTER, "我明天早上去公司");
        r.type("wojiaoxiaoming");
        r.key(INK_EDIT_LEFT);
        r.key(INK_ESC);
        assert(f.raw == "wojiaoxiaoming"sv && !*f.commit);
        r.key(INK_ESC);
        assert(!*f.raw && !*f.commit);
        std::ofstream(settings) << "mixed=0\ncorrect=0\ncount=3\n";
        r.type("nihoa");
        assert(f.count == 3 && f.words[0] != "你好"sv);
        ink_clear(r.session);
        r.type("woyonggithub");
        assert(!f.count || f.words[0] != "我用 GitHub"sv);
        ink_clear(r.session);
        assert(!fs::exists(argv[3]));

        std::ofstream(settings) << "learning=1\n";
        r.type("xihu");
        r.first("西湖");
        r.commit(INK_PICK, "洗护", 1);
        r.type("xihu");
        r.commit('2', "洗护");
        r.type("xihu");
        r.commit(' ', "洗护");
        std::ofstream(settings) << "learning=0\n";
        r.type("xihu");
        r.commit(' ', "西湖");
    }
    std::ofstream(settings) << "learning=1\n";
    {
        Replay preview(argv[1], argv[2], nullptr);
        preview.type("xihu");
        preview.commit(' ', "西湖");
        Replay fresh(argv[1], argv[2], argv[3]);
        fresh.type("xihu");
        fresh.commit(' ', "洗护");
    }
    {
        // Use a regular file as an invalid profile directory. Keep the current keystroke.
        Replay broken(argv[1], argv[2], settings.c_str());
        broken.key('n');
        assert(broken.frame.diagnostic == INK_PROFILE_UNAVAILABLE);
        broken.type("ihao");
        broken.commit(' ', "你好");
    }
    // A context-only Space should not globally promote a homophone.
    // An explicit replacement should follow the user's frequency threshold.
    std::ofstream(settings) << "learning=1\nlearn_after=1\n";
    {
        const auto profile = fs::path(argv[2]) / "corrections";
        Replay r(argv[1], argv[2], profile.c_str());
        ink_preceding(r.session, "明天上午");
        r.type("jiudian");
        r.commit(' ', "九点");
        ink_clear(r.session);
        r.type("jiudian");
        r.first("酒店");
        r.commit(INK_REPLACE, "九点", 1);
        ink_clear(r.session);
        r.type("jiudian");
        r.first("九点");
        ink_clear(r.session);
        r.type("shurufaa");
        auto &f = r.frame;
        assert(f.count >= 2 && f.words[1] == "输入法"sv);
        assert(ink_key(r.session, INK_REPLACE, 0, f.token, 1, &f) == 5);
        r.commit(' ', "输入法啊");
    }
    // Manual edits use the personal profile even with automatic learning off.
    std::ofstream(settings) << "personal=1\nlearning=0\n";
    {
        const auto profile = fs::path(argv[2]) / "manual";
        Replay r(argv[1], argv[2], profile.c_str());
        ink_prepare(r.runtime,1);
        auto &f = r.frame;
        r.type("xihu");
        assert(f.count >= 2 && (f.actions[1] & INK_CAN_PIN));
        auto previous = f.token;
        r.key(INK_FIX_2, 1);
        assert(!*f.commit && f.words[1] == "洗护"sv && (f.actions[1] & INK_FIXED));
        assert(ink_key(r.session, INK_REMOVE, 0, previous, 1, &f) == 5);
        r.key(INK_UNFIX, 1);
        assert(!(f.actions[1] & INK_FIXED));
        r.key(INK_PIN, 1);
        r.first("洗护");
        r.commit(INK_LAST, "护");
        ink_idle(r.session);
        r.type("xihu");
        r.first("洗护");
        r.key(INK_REMOVE, 0);
        assert(!*f.commit && f.count && f.words[0] != "洗护"sv);
        ink_clear(r.session);
        r.type("ni");
        assert(!(f.actions[0] & INK_CAN_REMOVE));
        r.key(INK_PUNCT);
        assert(!f.chinese && f.raw == "ni"sv);
        r.commit(INK_FINISH, "你");
        ink_idle(r.session);
        r.type("ni");
        assert(!f.chinese);
        r.commit(INK_FINISH, "你");
    }
    ink_shutdown();
    std::cout << "Input core replay OK\n";
}
