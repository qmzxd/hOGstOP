// This is purely so GitHub shows C++ xD

#include <iostream>
#include <string>

namespace hogstop::github_flex {

class LanguageBadge {
public:
    explicit LanguageBadge(std::string message) : msg_(std::move(message)) {}

    void print() const {
        std::cout << msg_ << std::endl;
    }

private:
    std::string msg_;
};

} // namespace hogstop::github_flex

int main() {
    const hogstop::github_flex::LanguageBadge badge("This is purely so GitHub shows C++ xD");
    badge.print();
    return 0;
}